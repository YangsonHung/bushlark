use std::ffi::{OsStr, OsString};
use std::ops::Range;
use std::path::Path;

use serde::Serialize;

use crate::documents::DiffDocuments;
use crate::git::{CommandError, GitRequest, GitRunner, exact_pathspec};
use crate::status::{FileEntry, WorktreeSnapshot};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub worktree_id: String,
    pub file_id: String,
    pub staged_text: String,
    pub unstaged_text: String,
    pub staged_documents: Option<DiffDocuments>,
    pub unstaged_documents: Option<DiffDocuments>,
    pub selection: Option<DiffSelection>,
    #[serde(skip)]
    pub(crate) can_unstage: bool,
    #[serde(skip)]
    pub(crate) index_mode: u32,
}

impl FileDiff {
    pub fn text_layers(&self) -> Option<[&str; 3]> {
        if self.index_mode == 0
            || !self.staged_text.is_empty() && self.staged_documents.is_none()
            || !self.unstaged_text.is_empty() && self.unstaged_documents.is_none()
        {
            return None;
        }
        let staged = self.staged_documents.as_ref();
        let unstaged = self.unstaged_documents.as_ref();
        let index = staged
            .map(|d| d.after.as_str())
            .or_else(|| unstaged.map(|d| d.before.as_str()))?;
        Some([
            staged.map_or(index, |d| d.before.as_str()),
            index,
            unstaged.map_or(index, |d| d.after.as_str()),
        ])
    }

    pub fn hunks(&self, staged: bool) -> Vec<DiffHunk> {
        if !staged {
            return self
                .selection
                .as_ref()
                .map(|selection| selection.hunks.clone())
                .unwrap_or_default();
        }
        if !self.can_unstage {
            return Vec::new();
        }
        hunk_ranges(self.staged_text.as_bytes())
            .into_iter()
            .enumerate()
            .map(|(index, range)| DiffHunk {
                index,
                text: self.staged_text[range].to_string(),
            })
            .collect()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffSelection {
    pub diff_id: String,
    pub hunks: Vec<DiffHunk>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiffHunk {
    pub index: usize,
    pub text: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StageHunkOutcome {
    Staged,
    StaleDiff,
    Failed,
}

#[derive(Debug, Serialize)]
pub struct StageHunkResult {
    pub outcome: StageHunkOutcome,
    pub snapshot: WorktreeSnapshot,
    pub diff: Option<FileDiff>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CommandError>,
}

#[derive(Default)]
pub(crate) struct DiffState {
    pub(crate) active: Option<DiffSnapshot>,
    sequence: u64,
}

impl DiffState {
    pub(crate) fn update(
        &mut self,
        worktree_id: &str,
        file: &FileEntry,
        staged: Vec<u8>,
        unstaged: Vec<u8>,
        staged_documents: Option<DiffDocuments>,
        unstaged_documents: Option<DiffDocuments>,
    ) -> FileDiff {
        let unstaged_text = String::from_utf8_lossy(&unstaged).into_owned();
        self.active = None;
        let selection = if file.can_stage {
            let hunks = hunk_ranges(&unstaged);
            if hunks.is_empty() {
                None
            } else {
                self.sequence += 1;
                let id = format!("{worktree_id}:diff:{}", self.sequence);
                let selection = DiffSelection {
                    diff_id: id.clone(),
                    hunks: hunks
                        .iter()
                        .enumerate()
                        .map(|(index, range)| DiffHunk {
                            index,
                            text: String::from_utf8_lossy(&unstaged[range.clone()]).into_owned(),
                        })
                        .collect(),
                };
                self.active = Some(DiffSnapshot {
                    id,
                    file_id: file.view.id.clone(),
                    path: file.path.clone(),
                    raw_patch: unstaged,
                    hunks,
                });
                Some(selection)
            }
        } else {
            None
        };
        FileDiff {
            worktree_id: worktree_id.to_owned(),
            file_id: file.view.id.clone(),
            index_mode: file.versions.as_ref().map_or(0, |v| v.index_mode),
            can_unstage: file.view.index_status == 'M'
                && staged_documents.is_some()
                && !staged
                    .split(|byte| *byte == b'\n')
                    .any(|line| line.starts_with(b"old mode ")),
            staged_text: String::from_utf8_lossy(&staged).into_owned(),
            unstaged_text,
            staged_documents,
            unstaged_documents,
            selection,
        }
    }
}

pub(crate) struct DiffSnapshot {
    pub(crate) id: String,
    pub(crate) file_id: String,
    pub(crate) path: OsString,
    pub(crate) raw_patch: Vec<u8>,
    hunks: Vec<Range<usize>>,
}

impl DiffSnapshot {
    pub(crate) fn patch_for(&self, index: usize) -> Result<Vec<u8>, CommandError> {
        let selected = self
            .hunks
            .get(index)
            .ok_or_else(|| CommandError::new("invalid_request", "指定的区块不在当前 diff 中。"))?;
        let mut patch = Vec::with_capacity(self.hunks[0].start + selected.len());
        patch.extend_from_slice(&self.raw_patch[..self.hunks[0].start]);
        patch.extend_from_slice(&self.raw_patch[selected.clone()]);
        Ok(patch)
    }
}

pub(crate) fn read_patch(
    git: &dyn GitRunner,
    root: &Path,
    file: &FileEntry,
    staged: bool,
) -> Result<Vec<u8>, CommandError> {
    let untracked = file.view.worktree_status == '?';
    if untracked && staged {
        return Ok(Vec::new());
    }

    let mut args = [
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
        "--binary",
        "--full-index",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--unified=3",
        "--inter-hunk-context=0",
    ]
    .map(OsStr::new)
    .to_vec();
    if staged {
        args.push(OsStr::new("--cached"));
    } else if untracked {
        args.push(OsStr::new("--no-index"));
    }
    args.push(OsStr::new("--"));
    let paths = if untracked {
        // Git treats "-" as stdin when comparing two paths outside the index.
        let path = if file.path == "-" {
            OsString::from("./-")
        } else {
            file.path.clone()
        };
        vec![OsString::from("/dev/null"), path]
    } else {
        let mut paths = vec![exact_pathspec(&file.path)];
        if staged && let Some(source) = &file.renamed_from {
            paths.push(exact_pathspec(source));
        }
        paths
    };
    args.extend(paths.iter().map(OsString::as_os_str));

    let output = git.run(GitRequest {
        root: Some(root),
        args: &args,
        input: None,
        editor: None,
    })?;
    let has_untracked_patch =
        untracked && output.status.code() == Some(1) && !output.stdout.is_empty();
    if output.status.success() || has_untracked_patch {
        Ok(output.stdout)
    } else {
        Err(CommandError::from_git(
            "git_failed",
            "Git 读取文件 diff 失败。",
            &output,
        ))
    }
}

pub(crate) fn apply_patch(
    git: &dyn GitRunner,
    root: &Path,
    patch: &[u8],
    check: bool,
) -> Result<(), CommandError> {
    let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
    if check {
        args.push("--check");
    }
    args.push("-");
    let args = args.into_iter().map(OsStr::new).collect::<Vec<_>>();
    let output = git.run(GitRequest {
        root: Some(root),
        args: &args,
        input: Some(patch),
        editor: None,
    })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(CommandError::from_git(
            "git_failed",
            "Git 暂存区块失败。",
            &output,
        ))
    }
}

pub(crate) fn hunk_ranges(patch: &[u8]) -> Vec<Range<usize>> {
    let mut hunks = Vec::<Range<usize>>::new();
    let mut offset = 0;
    for line in patch.split_inclusive(|byte| *byte == b'\n') {
        if line.starts_with(b"@@ ") {
            if let Some(previous) = hunks.last_mut() {
                previous.end = offset;
            }
            hunks.push(offset..patch.len());
        }
        offset += line.len();
    }
    hunks
}
