use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::{Component, Path};
use std::process::ChildStdout;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::git::{CommandError, GitRequest, GitRunner, HistoryControl, io_failed, line, run};

const PAGE_SIZE: usize = 200;
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct HistoryFilters {
    pub author: Option<String>,
    pub current_author: bool,
    pub since: Option<i64>,
    pub until: Option<i64>,
    pub path: Option<String>,
    pub follow: bool,
    pub lines: Option<(usize, usize)>,
    pub text: String,
    pub match_case: bool,
    pub regex: bool,
    pub all_branches: bool,
    pub first_parent: bool,
    pub hide_merges: bool,
    pub date_order: bool,
    pub only_oids: Option<HashSet<String>>,
}

impl HistoryFilters {
    pub(crate) fn validate(&self) -> Result<(), CommandError> {
        if self.lines.is_some_and(|(start, end)| {
            start == 0
                || end < start
                || self.all_branches
                || self.path.as_deref().is_none_or(str::is_empty)
        }) {
            return Err(CommandError::new(
                "invalid_request",
                "行历史需要单个文件和一个历史范围。",
            ));
        }
        if self.text.contains(['\0', '\r', '\n'])
            || self
                .author
                .as_deref()
                .is_some_and(|author| author.contains(['\0', '\r', '\n']))
        {
            return Err(CommandError::new(
                "invalid_request",
                "搜索条件必须为单行文本。",
            ));
        }
        if self.since.is_some_and(|date| date < 0)
            || self.until.is_some_and(|date| date < 0)
            || self
                .since
                .zip(self.until)
                .is_some_and(|(since, until)| since > until)
        {
            return Err(CommandError::new(
                "invalid_request",
                "请输入有效的提交日期范围。",
            ));
        }
        if let Some(path) = self.path.as_deref()
            && (path.contains('\0')
                || Path::new(path).is_absolute()
                || Path::new(path)
                    .components()
                    .any(|component| component == Component::ParentDir))
        {
            return Err(CommandError::new(
                "invalid_request",
                "请输入仓库内的相对路径。",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub worktree_id: String,
    pub history_id: String,
    pub head_oid: String,
    pub rows: Vec<HistoryRow>,
    pub exhausted: bool,
    #[serde(skip)]
    pub git_read_ms: f64,
    #[serde(skip)]
    pub layout_ms: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    pub oid: String,
    pub parent_oids: Vec<String>,
    pub summary: String,
    pub author_name: String,
    pub committed_at: i64,
    pub node_column: usize,
    pub segments: Vec<GraphSegment>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphSegment {
    pub from_column: usize,
    pub from_edge: RowEdge,
    pub to_column: usize,
    pub to_edge: RowEdge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowEdge {
    Top,
    Center,
    Bottom,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRefs {
    pub worktree_id: String,
    pub refs: Vec<HistoryRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HistoryRef {
    pub object_oid: String,
    pub id: String,
    pub name: String,
    pub oid: String,
    pub kind: HistoryRefKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryRefKind {
    Local,
    Remote,
    Tag,
}

pub(crate) fn read_refs(git: &dyn GitRunner, root: &Path) -> Result<Vec<HistoryRef>, CommandError> {
    let output = run(
        git,
        Some(root),
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objectname)%00%(objecttype)%00%(*objectname)%00%(*objecttype)%00%(symref)",
            "refs/heads/",
            "refs/remotes/",
            "refs/tags/",
        ],
    )?;
    if !output.status.success() {
        return Err(CommandError::from_git(
            "git_failed",
            "Git 读取分支和标签失败。",
            &output,
        ));
    }

    let malformed = || CommandError::new("git_failed", "Git 返回了不完整的引用记录。");
    let mut refs = Vec::new();
    for entry in line(&output.stdout)
        .split(|byte| *byte == b'\n')
        .filter(|entry| !entry.is_empty())
    {
        let fields = entry.split(|byte| *byte == 0).collect::<Vec<_>>();
        let [reference, oid, object_type, peeled_oid, peeled_type, symref] = fields.as_slice()
        else {
            return Err(malformed());
        };
        let (kind, name) = if let Some(name) = reference.strip_prefix(b"refs/heads/") {
            (HistoryRefKind::Local, name)
        } else if let Some(name) = reference.strip_prefix(b"refs/remotes/") {
            if !symref.is_empty() && name.ends_with(b"/HEAD") {
                continue;
            }
            (HistoryRefKind::Remote, name)
        } else if let Some(name) = reference.strip_prefix(b"refs/tags/") {
            (HistoryRefKind::Tag, name)
        } else {
            return Err(malformed());
        };
        let commit_oid = match (*object_type, *peeled_type) {
            (b"commit", _) => std::str::from_utf8(oid)
                .map_err(|_| malformed())?
                .to_owned(),
            (b"tag", b"commit") => std::str::from_utf8(peeled_oid)
                .map_err(|_| malformed())?
                .to_owned(),
            (b"tag", b"tag") => {
                // for-each-ref dereferences one tag object.
                let oid = std::str::from_utf8(oid).map_err(|_| malformed())?;
                let revision = format!("{oid}^{{commit}}");
                let peeled = run(
                    git,
                    Some(root),
                    &["rev-parse", "--verify", "--quiet", &revision],
                )?;
                if !peeled.status.success() {
                    continue;
                }
                std::str::from_utf8(line(&peeled.stdout))
                    .map_err(|_| malformed())?
                    .to_owned()
            }
            _ => continue,
        };
        let id = std::str::from_utf8(reference)
            .map(str::to_owned)
            .unwrap_or_else(|_| format!("{reference:02x?}"));
        refs.push(HistoryRef {
            object_oid: std::str::from_utf8(oid)
                .map_err(|_| malformed())?
                .to_owned(),
            id,
            name: String::from_utf8_lossy(name).into_owned(),
            oid: commit_oid,
            kind,
        });
    }
    Ok(refs)
}

#[derive(Clone)]
pub(crate) struct CommitMetadata {
    pub(crate) parent_oids: Vec<String>,
    pub(crate) author_name: String,
    pub(crate) committed_at: i64,
}

pub(crate) struct HistorySession {
    pub(crate) id: String,
    pub(crate) head_oid: String,
    pub(crate) tracks_head: bool,
    rewrites_parents: bool,
    control: Arc<HistoryControl>,
    timing_claimed: AtomicBool,
    cursor: Mutex<HistoryCursor>,
}

impl HistorySession {
    pub(crate) fn start(
        git: &dyn GitRunner,
        root: &Path,
        id: String,
        head_oid: String,
        tracks_head: bool,
        filters: Option<&HistoryFilters>,
    ) -> Result<Self, CommandError> {
        let start = Instant::now();
        let defaults = HistoryFilters::default();
        let filters = filters.unwrap_or(&defaults);
        let current = if filters.current_author {
            Some(crate::identity::author_pattern(git, root, filters.regex)?)
        } else {
            None
        };
        let author = current
            .as_deref()
            .or(filters.author.as_deref())
            .filter(|s| !s.is_empty());
        let path = filters.path.as_deref().filter(|path| !path.is_empty());
        let filtered = author.is_some()
            || path.is_some()
            || filters.since.is_some()
            || filters.until.is_some()
            || !filters.text.is_empty()
            || filters.only_oids.is_some()
            || filters.hide_merges;

        let mut args = Vec::<OsString>::new();
        if path.is_some() {
            args.push("--literal-pathspecs".into());
        }
        args.extend(
            [
                "log",
                if filters.date_order {
                    "--date-order"
                } else {
                    "--topo-order"
                },
                "--no-color",
                "--no-notes",
                "--no-decorate",
                "--no-show-signature",
                "-z",
                "--format=%H%x00%P%x00%s%x00%an%x00%ct",
            ]
            .map(OsString::from),
        );
        if filters.only_oids.as_ref().is_some_and(HashSet::is_empty) {
            args.push("--max-count=0".into());
        }
        if filters.all_branches {
            args.extend(["--branches", "--remotes", "--tags"].map(OsString::from));
        }
        if filters.first_parent {
            args.push("--first-parent".into());
        }
        if filters.hide_merges {
            args.push("--no-merges".into());
        }
        if path.is_some() {
            args.push("--parents".into());
        }
        if let (Some(path), Some((start, end))) = (path, filters.lines) {
            args.push("--no-patch".into());
            args.push(format!("-L{start},{end}:{path}").into());
        } else if filters.follow && path.is_some() {
            args.push("--follow".into());
        }
        if author.is_some() || !filters.text.is_empty() {
            args.push(
                if filters.regex {
                    "--extended-regexp"
                } else {
                    "--fixed-strings"
                }
                .into(),
            );
            if !filters.match_case {
                args.push("--regexp-ignore-case".into());
            }
        }
        if let Some(author) = author {
            args.push(format!("--author={author}").into());
        }
        if !filters.text.is_empty() {
            args.push(format!("--grep={}", filters.text).into());
        }
        if let Some(since) = filters.since {
            args.push(format!("--since-as-filter=@{since} +0000").into());
        }
        if let Some(until) = filters.until {
            args.push(format!("--until=@{until} +0000").into());
        }
        args.push(head_oid.as_str().into());
        args.push("--".into());
        if filters.lines.is_none() {
            args.extend(path.map(OsString::from));
        }
        let args = args.iter().map(OsString::as_os_str).collect::<Vec<_>>();
        let process = git.start_history(GitRequest {
            root: Some(root),
            args: &args,
            input: None,
            editor: None,
        })?;
        let reader = CommitReader(BufReader::new(process.stdout));
        Ok(Self {
            id,
            head_oid,
            tracks_head,
            rewrites_parents: path.is_some(),
            control: process.control,
            timing_claimed: AtomicBool::new(false),
            cursor: Mutex::new(HistoryCursor {
                reader: if filtered {
                    HistoryReader::FilteredStream(reader, filters.only_oids.clone())
                } else {
                    HistoryReader::Stream(reader)
                },
                layout: GraphLayout {
                    first_parent: filters.first_parent,
                    ..Default::default()
                },
                returned_commits: HashMap::new(),
                exhausted: false,
                process_start_ms: millis_since(start),
            }),
        })
    }

    pub(crate) fn next_page(&self, worktree_id: &str) -> Result<HistoryPage, CommandError> {
        self.page(worktree_id, PAGE_SIZE)
    }

    pub(crate) fn selected_commit(
        &self,
        git: &dyn GitRunner,
        root: &Path,
        oid: &str,
    ) -> Result<CommitMetadata, CommandError> {
        let mut commit = self
            .cursor
            .lock()
            .expect("history cursor lock poisoned")
            .returned_commits
            .get(oid)
            .cloned()
            .ok_or_else(|| {
                CommandError::new("stale_selection", "提交选择已失效，请重新选择提交。")
            })?;

        if self.rewrites_parents {
            // Path-limited log output uses simplified parents for the graph.
            let output = run(
                git,
                Some(root),
                &[
                    "show",
                    "--no-patch",
                    "--no-notes",
                    "--no-decorate",
                    "--no-show-signature",
                    "--format=%P",
                    oid,
                    "--",
                ],
            )?;
            if !output.status.success() {
                return Err(CommandError::from_git(
                    "git_failed",
                    "Git 读取提交父节点失败。",
                    &output,
                ));
            }
            commit.parent_oids = std::str::from_utf8(&output.stdout)
                .map_err(|_| malformed_history())?
                .split_ascii_whitespace()
                .map(str::to_owned)
                .collect();
        }
        Ok(commit)
    }

    fn page(&self, worktree_id: &str, page_size: usize) -> Result<HistoryPage, CommandError> {
        let mut cursor = self.cursor.lock().expect("history cursor lock poisoned");
        let read_started = Instant::now();
        let mut commits = Vec::with_capacity(page_size);
        if !cursor.exhausted {
            for _ in 0..page_size {
                match cursor.reader.next()? {
                    Some(record) => commits.push(record),
                    None => {
                        cursor.exhausted = true;
                        break;
                    }
                }
            }
            if cursor.exhausted {
                self.control.finish()?;
            }
        }
        let git_read_ms = millis_since(read_started) + std::mem::take(&mut cursor.process_start_ms);

        let layout_started = Instant::now();
        let HistoryCursor { reader, layout, .. } = &mut *cursor;
        let visible = reader.visible_oids();
        let rows = commits
            .into_iter()
            .map(|commit| layout.add(commit, visible))
            .collect::<Vec<_>>();
        for row in &rows {
            cursor.returned_commits.insert(
                row.oid.clone(),
                CommitMetadata {
                    parent_oids: row.parent_oids.clone(),
                    author_name: row.author_name.clone(),
                    committed_at: row.committed_at,
                },
            );
        }
        let layout_ms = millis_since(layout_started);

        Ok(HistoryPage {
            worktree_id: worktree_id.to_owned(),
            history_id: self.id.clone(),
            head_oid: self.head_oid.clone(),
            rows,
            exhausted: cursor.exhausted,
            git_read_ms,
            layout_ms,
        })
    }

    pub(crate) fn claim_timing(&self) -> bool {
        !self.timing_claimed.swap(true, Ordering::AcqRel)
    }

    pub(crate) fn cancel(&self) {
        self.control.cancel();
    }
}

fn millis_since(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1_000.0
}

struct HistoryCursor {
    reader: HistoryReader,
    layout: GraphLayout,
    returned_commits: HashMap<String, CommitMetadata>,
    exhausted: bool,
    process_start_ms: f64,
}

enum HistoryReader {
    Stream(CommitReader),
    FilteredStream(CommitReader, Option<HashSet<String>>),
    Buffered {
        commits: std::vec::IntoIter<Commit>,
        visible: HashSet<String>,
    },
}

impl HistoryReader {
    fn next(&mut self) -> Result<Option<Commit>, CommandError> {
        match self {
            Self::Stream(reader) => reader.next(),
            Self::FilteredStream(reader, only) => {
                let mut commits = Vec::new();
                while let Some(commit) = reader.next()? {
                    if only.as_ref().is_none_or(|oids| oids.contains(&commit.oid)) {
                        commits.push(commit);
                    }
                }
                let visible = commits.iter().map(|commit| commit.oid.clone()).collect();
                let mut commits = commits.into_iter();
                let first = commits.next();
                *self = Self::Buffered { commits, visible };
                Ok(first)
            }
            Self::Buffered { commits, .. } => Ok(commits.next()),
        }
    }

    fn visible_oids(&self) -> Option<&HashSet<String>> {
        match self {
            Self::Buffered { visible, .. } => Some(visible),
            _ => None,
        }
    }
}

struct CommitReader<R = BufReader<ChildStdout>>(R);

impl<R: BufRead> CommitReader<R> {
    fn next(&mut self) -> Result<Option<Commit>, CommandError> {
        let Some(oid) = self.read_field()? else {
            return Ok(None);
        };
        let parents = self.read_field()?.ok_or_else(malformed_history)?;
        let summary = self.read_field()?.ok_or_else(malformed_history)?;
        let author_name = self.read_field()?.ok_or_else(malformed_history)?;
        let timestamp = self.read_field()?.ok_or_else(malformed_history)?;
        let committed_at = std::str::from_utf8(&timestamp)
            .map_err(|_| malformed_history())?
            .parse()
            .map_err(|_| malformed_history())?;
        let oid = String::from_utf8(oid).map_err(|_| malformed_history())?;
        let parents = String::from_utf8(parents).map_err(|_| malformed_history())?;
        Ok(Some(Commit {
            oid,
            parents: parents
                .split_ascii_whitespace()
                .map(str::to_owned)
                .collect(),
            summary: String::from_utf8_lossy(&summary).into_owned(),
            author_name: String::from_utf8_lossy(&author_name).into_owned(),
            committed_at,
        }))
    }

    fn read_field(&mut self) -> Result<Option<Vec<u8>>, CommandError> {
        let mut bytes = Vec::new();
        if self.0.read_until(0, &mut bytes).map_err(io_failed)? == 0 {
            return Ok(None);
        }
        if bytes.pop() != Some(0) {
            return Err(malformed_history());
        }
        Ok(Some(bytes))
    }
}

fn malformed_history() -> CommandError {
    CommandError::new("git_failed", "Git 返回了不完整的提交记录。")
}

struct Commit {
    oid: String,
    parents: Vec<String>,
    summary: String,
    author_name: String,
    committed_at: i64,
}

pub struct BranchHistory {
    pub oid: String,
    pub rows: Vec<HistoryRow>,
}

impl crate::WorktreeSession {
    pub fn branch_comparison(
        &self,
        left: &str,
        right: &str,
    ) -> Result<[BranchHistory; 2], CommandError> {
        let left = self.resolve_commit(left)?;
        let right = self.resolve_commit(right)?;
        let range = format!("{left}...{right}");
        let output = run(
            self.git.as_ref(),
            Some(&self.root),
            &[
                "log",
                "--topo-order",
                "--left-right",
                "--no-color",
                "--no-notes",
                "--no-decorate",
                "--no-show-signature",
                "-z",
                "--format=%m%H%x00%P%x00%s%x00%an%x00%ct",
                &range,
                "--",
            ],
        )?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法比较分支。",
                &output,
            ));
        }
        let mut reader = CommitReader(output.stdout.as_slice());
        let mut sides = [Vec::new(), Vec::new()];
        while let Some(mut commit) = reader.next()? {
            let index = match commit.oid.as_bytes().first() {
                Some(b'<') => 0,
                Some(b'>') => 1,
                _ => return Err(malformed_history()),
            };
            commit.oid.remove(0);
            sides[index].push(commit);
        }
        let [a, b] = sides;
        let history = |oid, commits: Vec<Commit>| {
            let visible = commits.iter().map(|c| c.oid.clone()).collect();
            let mut layout = GraphLayout::default();
            let rows = commits
                .into_iter()
                .map(|c| layout.add(c, Some(&visible)))
                .collect();
            BranchHistory { oid, rows }
        };
        self.ensure_open()?;
        Ok([history(left, a), history(right, b)])
    }
}

#[derive(Default)]
struct GraphLayout {
    lanes: Vec<Option<String>>,
    first_parent: bool,
}

impl GraphLayout {
    fn add(&mut self, commit: Commit, visible: Option<&HashSet<String>>) -> HistoryRow {
        let expected_column = self.find(&commit.oid);
        let node_column = expected_column.unwrap_or_else(|| self.free_column());
        let mut segments = Vec::new();
        for (column, lane) in self.lanes.iter().enumerate() {
            if lane.is_some() {
                let exit = if column == node_column {
                    RowEdge::Center
                } else {
                    RowEdge::Bottom
                };
                segments.push(GraphSegment {
                    from_column: column,
                    from_edge: RowEdge::Top,
                    to_column: column,
                    to_edge: exit,
                });
            }
        }

        self.lanes[node_column] = None;
        let graph_parents = commit
            .parents
            .iter()
            .take(if self.first_parent {
                1
            } else {
                commit.parents.len()
            })
            .filter(|parent| visible.is_none_or(|shown| shown.contains(*parent)));
        for (index, parent) in graph_parents.enumerate() {
            let column = self.find(parent).unwrap_or_else(|| {
                if index == 0 {
                    node_column
                } else {
                    self.free_column()
                }
            });
            self.lanes[column] = Some(parent.clone());
            segments.push(GraphSegment {
                from_column: node_column,
                from_edge: RowEdge::Center,
                to_column: column,
                to_edge: RowEdge::Bottom,
            });
        }
        while self.lanes.last().is_some_and(Option::is_none) {
            self.lanes.pop();
        }
        HistoryRow {
            oid: commit.oid,
            parent_oids: commit.parents,
            summary: commit.summary,
            author_name: commit.author_name,
            committed_at: commit.committed_at,
            node_column,
            segments,
        }
    }

    fn find(&self, oid: &str) -> Option<usize> {
        self.lanes
            .iter()
            .position(|lane| lane.as_deref() == Some(oid))
    }

    fn free_column(&mut self) -> usize {
        if let Some(column) = self.lanes.iter().position(Option::is_none) {
            column
        } else {
            self.lanes.push(None);
            self.lanes.len() - 1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(oid: &str, parents: &[&str]) -> Commit {
        Commit {
            oid: oid.to_owned(),
            parents: parents.iter().map(|parent| (*parent).to_owned()).collect(),
            summary: oid.to_owned(),
            author_name: "Fixture".into(),
            committed_at: 0,
        }
    }

    #[test]
    fn preserves_both_merge_lanes_across_batches() {
        let mut layout = GraphLayout::default();
        let merge = layout.add(commit("merge", &["main", "topic"]), None);
        let topic = layout.add(commit("topic", &["root"]), None);

        // The next batch starts with the merge's other parent.
        let main = layout.add(commit("main", &["root"]), None);
        let root = layout.add(commit("root", &[]), None);

        assert_eq!(merge.node_column, 0);
        assert_eq!(topic.node_column, 1);
        assert_eq!(main.node_column, 0);
        assert_eq!(root.node_column, 1);
        assert!(main.segments.iter().any(|segment| {
            segment.from_column == 0
                && segment.from_edge == RowEdge::Center
                && segment.to_column == root.node_column
                && segment.to_edge == RowEdge::Bottom
        }));
        assert!(root.segments.iter().any(|segment| {
            segment.from_column == root.node_column
                && segment.from_edge == RowEdge::Top
                && segment.to_edge == RowEdge::Center
        }));
    }
}
