use std::path::Path;

use super::PushPreview;
use crate::{CommandError, WorktreeSession};

#[derive(Clone, Debug, Default)]
pub struct RepositoryInfo {
    pub remotes: Vec<RemoteInfo>,
    pub upstream: Option<UpstreamInfo>,
    pub stashes: Vec<StashEntry>,
    pub worktrees: Vec<WorktreeInfo>,
}

impl RepositoryInfo {
    pub fn remote_branch(&self, name: &str) -> Option<(usize, String)> {
        let reference = format!("refs/remotes/{name}");
        let mut matches = self
            .remotes
            .iter()
            .enumerate()
            .filter_map(|(index, remote)| {
                remote
                    .source_branch(&reference)
                    .map(|branch| (index, branch))
            });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }
}

#[derive(Clone, Debug)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
    fetch: Vec<String>,
}

fn capture<'a>(pattern: &str, reference: &'a str) -> Option<&'a str> {
    if let Some((prefix, suffix)) = pattern.split_once('*') {
        return reference.strip_prefix(prefix)?.strip_suffix(suffix);
    }
    (pattern == reference).then_some("")
}

impl RemoteInfo {
    fn map_reference(&self, reference: &str, reverse: bool) -> Option<String> {
        let mut result = None;
        for entry in &self.fetch {
            let Some((source, local)) = entry.trim_start_matches('+').split_once(':') else {
                continue;
            };
            let (from, to) = if reverse {
                (local, source)
            } else {
                (source, local)
            };
            let Some(value) = capture(from, reference) else {
                continue;
            };
            let mapped = to.replacen('*', value, 1);
            let source = if reverse { mapped.as_str() } else { reference };
            if self
                .fetch
                .iter()
                .filter_map(|item| item.strip_prefix('^'))
                .any(|exclusion| capture(exclusion, source).is_some())
            {
                continue;
            }
            if result.as_ref().is_some_and(|previous| *previous != mapped) {
                return None;
            }
            result = Some(mapped);
        }
        result
    }

    pub(crate) fn source_branch(&self, tracking: &str) -> Option<String> {
        let reference = self.map_reference(tracking, true)?;
        reference.strip_prefix("refs/heads/").map(str::to_owned)
    }

    pub(super) fn tracking_ref(&self, branch: &str) -> Option<String> {
        let local = self.map_reference(&format!("refs/heads/{branch}"), false)?;
        if !local.starts_with("refs/remotes/")
            || self.source_branch(&local).as_deref() != Some(branch)
        {
            return None;
        }
        Some(local)
    }
}

#[derive(Clone, Debug)]
pub struct UpstreamInfo {
    pub name: String,
    pub ahead: usize,
    pub behind: usize,
}

#[derive(Clone, Debug)]
pub struct StashEntry {
    pub index: usize,
    pub oid: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeInfo {
    pub path: String,
    pub branch: Option<String>,
    pub oid: String,
    pub locked: bool,
    pub current: bool,
    pub prunable: bool,
}

#[derive(Clone, Debug)]
pub struct PushCommit {
    pub oid: String,
    pub summary: String,
}

impl WorktreeSession {
    pub fn read_repository_info(&self) -> Result<RepositoryInfo, CommandError> {
        let _operation = self.diff.lock().expect("worktree operation lock poisoned");
        let info = RepositoryInfo {
            remotes: self.remote_info()?,
            upstream: self.upstream_info()?,
            stashes: self.stash_entries()?,
            worktrees: self.worktree_info()?,
        };
        self.ensure_open()?;
        Ok(info)
    }

    pub fn read_stash_diff(&self, stash: &StashEntry) -> Result<String, CommandError> {
        let _operation = self.diff.lock().expect("worktree operation lock poisoned");
        self.stash_contents(stash)
    }

    pub(crate) fn stash_contents(&self, stash: &StashEntry) -> Result<String, CommandError> {
        self.stash_selector(stash)?;
        self.inspect(&[
            "stash",
            "show",
            "--patch",
            "--binary",
            "--full-index",
            "--include-untracked",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            &stash.oid,
        ])
    }

    pub fn read_push_preview(
        &self,
        remote: &str,
        branch: &str,
        target: Option<&str>,
    ) -> Result<PushPreview, CommandError> {
        let _operation = self.diff.lock().expect("worktree operation lock poisoned");
        let target = self.push_target(remote, branch, target.unwrap_or(branch))?;
        let exclude = target
            .destination_oid
            .as_ref()
            .filter(|_| target.same_endpoint())
            .map(|oid| format!("^{oid}"));
        let mut args = vec![
            "--no-replace-objects",
            "log",
            "-z",
            "--no-show-signature",
            "--format=%H %s",
            &target.source_oid,
        ];
        if let Some(exclude) = &exclude {
            args.push(exclude);
        }
        args.push("--");
        let commits = self
            .operation_output(&args)?
            .split_terminator('\0')
            .map(|entry| {
                let (oid, summary) = entry.split_once(' ').ok_or_else(malformed)?;
                Ok(PushCommit {
                    oid: oid.into(),
                    summary: summary.into(),
                })
            })
            .collect::<Result<_, CommandError>>()?;
        Ok(PushPreview { commits, target })
    }

    pub fn outgoing_commit_files(&self, oid: &str) -> Result<Vec<crate::CommitFile>, CommandError> {
        self.ensure_open()?;
        if !matches!(oid.len(), 40 | 64) || !oid.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(malformed());
        }
        let output = crate::git::run(
            self.git.as_ref(),
            Some(&self.root),
            &[
                "--no-replace-objects",
                "diff-tree",
                "--no-commit-id",
                "--root",
                "--diff-merges=first-parent",
                "-r",
                "-M",
                "--raw",
                "--no-abbrev",
                "-z",
                oid,
                "--",
            ],
        )?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "无法读取待推送文件。",
                &output,
            ));
        }
        let files = crate::commit::parse_commit_files(oid, &output.stdout)?;
        Ok(files.into_iter().map(|file| file.view).collect())
    }

    pub(crate) fn remote_info(&self) -> Result<Vec<RemoteInfo>, CommandError> {
        let names = self.operation_output(&["remote"])?;
        names.lines().map(|name| self.remote_config(name)).collect()
    }

    pub(super) fn remote_config(&self, name: &str) -> Result<RemoteInfo, CommandError> {
        let url = self.operation_output(&["remote", "get-url", "--", name])?;
        let output = crate::git::run(
            self.git.as_ref(),
            Some(&self.root),
            &["config", "-z", "--get-all", &format!("remote.{name}.fetch")],
        )?;
        if !output.status.success() && output.status.code() != Some(1) {
            return Err(CommandError::from_git(
                "git_failed",
                "无法读取远程获取配置。",
                &output,
            ));
        }
        let rules = std::str::from_utf8(&output.stdout).map_err(|_| malformed())?;
        Ok(RemoteInfo {
            name: name.into(),
            url: display_url(url.trim_end()),
            fetch: rules.split_terminator('\0').map(str::to_owned).collect(),
        })
    }

    fn upstream_info(&self) -> Result<Option<UpstreamInfo>, CommandError> {
        let output = self.operation_output(&[
            "status",
            "--porcelain=v2",
            "--branch",
            "--ahead-behind",
            "--untracked-files=no",
        ])?;
        let mut headers = output.lines().take_while(|line| line.starts_with("# "));
        let Some(name) = headers.find_map(|line| line.strip_prefix("# branch.upstream ")) else {
            return Ok(None);
        };
        let Some(counts) = headers.find_map(|line| line.strip_prefix("# branch.ab +")) else {
            // Git omits counts when the upstream ref no longer exists.
            return Ok(None);
        };
        let (ahead, behind) = counts.split_once(" -").ok_or_else(malformed)?;
        Ok(Some(UpstreamInfo {
            name: name.into(),
            ahead: ahead.parse().map_err(|_| malformed())?,
            behind: behind.parse().map_err(|_| malformed())?,
        }))
    }

    fn stash_entries(&self) -> Result<Vec<StashEntry>, CommandError> {
        self.operation_output(&[
            "stash",
            "list",
            "-z",
            "--no-show-signature",
            "--format=%H %gs",
        ])?
        .split_terminator('\0')
        .enumerate()
        .map(|(index, entry)| {
            let (oid, message) = entry.split_once(' ').ok_or_else(malformed)?;
            Ok(StashEntry {
                index,
                oid: oid.into(),
                message: message.into(),
            })
        })
        .collect()
    }

    pub(crate) fn stash_selector(&self, stash: &StashEntry) -> Result<String, CommandError> {
        let entries = self.stash_entries()?;
        if entries
            .get(stash.index)
            .is_none_or(|entry| entry.oid != stash.oid)
        {
            return Err(CommandError::new(
                "stale_selection",
                "储藏记录已变化，请重新选择。",
            ));
        }
        Ok(format!("stash@{{{}}}", stash.index))
    }

    pub(super) fn worktree_info(&self) -> Result<Vec<WorktreeInfo>, CommandError> {
        let output = self.operation_output(&["worktree", "list", "--porcelain", "-z"])?;
        let mut result = Vec::new();
        for record in output.split_terminator("\0\0") {
            let mut fields = record.split('\0');
            let path = fields
                .next()
                .and_then(|line| line.strip_prefix("worktree "))
                .ok_or_else(malformed)?;
            let mut worktree = WorktreeInfo {
                path: path.into(),
                current: Path::new(path) == self.root,
                branch: None,
                oid: String::new(),
                locked: false,
                prunable: false,
            };
            for field in fields {
                let (key, value) = field.split_once(' ').unwrap_or((field, ""));
                match key {
                    "HEAD" => worktree.oid = value.into(),
                    "branch" => {
                        worktree.branch =
                            Some(value.strip_prefix("refs/heads/").unwrap_or(value).into())
                    }
                    "locked" => worktree.locked = true,
                    "prunable" => worktree.prunable = true,
                    _ => {}
                }
            }
            result.push(worktree);
        }
        Ok(result)
    }
}

fn malformed() -> CommandError {
    CommandError::new("git_failed", "Git 返回了不完整的仓库信息。")
}

pub(super) fn display_url(url: &str) -> String {
    let address = url.split(['?', '#', '\n', '\r']).next().unwrap_or_default();
    if let Some((scheme, rest)) = address.split_once("://") {
        let host_and_path = rest.rsplit_once('@').map_or(rest, |(_, suffix)| suffix);
        format!("{scheme}://{host_and_path}")
    } else if address.contains("::") {
        String::new()
    } else {
        address
            .rsplit_once('@')
            .map_or(address, |(_, suffix)| suffix)
            .into()
    }
}
