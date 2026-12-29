use std::collections::HashSet;
use std::ops::Range;

use crate::git::ObjectView;
use crate::{CommandError, HeadState, ShelfEntry, StashEntry, WorktreeSession};

#[derive(Clone)]
pub enum StoredSource {
    Stash(StashEntry),
    Shelf(ShelfEntry),
    Commit { oid: String, reverse: bool },
}

pub(crate) fn check_worktree_patch(patch: &str) -> Result<(), CommandError> {
    if patch.lines().any(|line| {
        line.ends_with(" 160000")
            && (line.starts_with("index ")
                || line.starts_with("new file mode ")
                || line.starts_with("deleted file mode ")
                || line.starts_with("old mode ")
                || line.starts_with("new mode "))
    }) {
        return Err(CommandError::new(
            "action_unavailable",
            "子模块提交只能应用到暂存区。",
        ));
    }
    Ok(())
}

pub struct StoredChanges {
    worktree_id: String,
    head: HeadState,
    source: StoredSource,
    pub(crate) patch: String,
    files: Vec<(String, Range<usize>)>,
}

impl StoredChanges {
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|(path, _)| path.as_str())
    }

    pub fn selected_patch(&self, selected: &[bool]) -> Result<String, CommandError> {
        if selected.len() != self.files.len() || !selected.iter().any(|&on| on) {
            return Err(CommandError::new("invalid_request", "请选择要应用的文件。"));
        }
        Ok(self
            .files
            .iter()
            .zip(selected)
            .filter(|(_, on)| **on)
            .map(|((_, range), _)| &self.patch[range.clone()])
            .collect())
    }
}

fn invalid() -> CommandError {
    CommandError::new("invalid_patch", "无法区分补丁中的文件，请改用整条记录。")
}

impl WorktreeSession {
    pub fn stored_changes(&self, mut source: StoredSource) -> Result<StoredChanges, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        let patch = match &mut source {
            StoredSource::Stash(stash) => self.stash_contents(stash)?,
            StoredSource::Shelf(entry) => self.shelf_contents(entry)?,
            StoredSource::Commit { oid, reverse } => {
                *oid = self.resolve_commit(oid)?;
                self.revision_patch(oid, *reverse, ObjectView::Repository)?
            }
        };
        let stats = self.apply_saved_patch(&patch, &["--numstat", "-z"])?;
        let mut paths = stats
            .strip_suffix(&[0])
            .ok_or_else(invalid)?
            .split(|b| *b == 0);
        let mut boundaries = patch
            .match_indices("diff --git ")
            .filter_map(|(i, _)| (i == 0 || patch.as_bytes()[i - 1] == b'\n').then_some(i))
            .chain([patch.len()])
            .peekable();
        let mut files: Vec<(String, Range<usize>)> = Vec::new();
        let mut seen = HashSet::new();
        while let Some(start) = boundaries.next() {
            let Some(&end) = boundaries.peek() else { break };
            let path = paths
                .next()
                .and_then(|row| row.splitn(3, |b| *b == b'\t').nth(2))
                .filter(|bytes| !bytes.is_empty())
                .ok_or_else(invalid)?;
            let path = std::str::from_utf8(path).map_err(|_| invalid())?;
            if !seen.insert(path) {
                // A mode change such as regular file to symlink is a deletion and addition at one path.
                let (_, previous) = files
                    .last_mut()
                    .filter(|(name, _)| name == path)
                    .ok_or_else(invalid)?;
                previous.end = end;
                continue;
            }
            files.push((path.to_owned(), start..end));
        }
        if paths.next().is_some() || files.is_empty() || !patch.starts_with("diff --git ") {
            return Err(invalid());
        }
        Ok(StoredChanges {
            worktree_id: self.id.clone(),
            head: crate::status::read_head(self.git.as_ref(), &self.root)?,
            source,
            patch,
            files,
        })
    }

    pub fn restore_stored_files(
        &self,
        changes: &StoredChanges,
        selected: &[bool],
    ) -> Result<(), CommandError> {
        self.apply_stored_changes(changes, selected, false)
    }

    pub fn apply_stored_changes(
        &self,
        changes: &StoredChanges,
        selected: &[bool],
        to_index: bool,
    ) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        if changes.worktree_id != self.id || state.head != changes.head {
            return Err(CommandError::new(
                "stale_selection",
                "工作树或分支已变化，请重新选择。",
            ));
        }
        let patch = changes.selected_patch(selected)?;
        if !to_index {
            check_worktree_patch(&patch)?;
        }
        let base = match &changes.source {
            StoredSource::Stash(stash) => {
                self.stash_selector(stash)?;
                Some(format!("{}^1", stash.oid))
            }
            StoredSource::Commit { oid, reverse: true } => Some(oid.clone()),
            StoredSource::Commit {
                oid,
                reverse: false,
            } => {
                let parents = self.inspect(&["rev-list", "--parents", "-n", "1", oid, "--"])?;
                parents.split_whitespace().nth(1).map(str::to_owned)
            }
            StoredSource::Shelf(entry) => {
                self.shelf_contents(entry)?;
                self.verify_shelf_baselines(&patch)?;
                None
            }
        };
        if !matches!(changes.source, StoredSource::Shelf(_)) {
            let differences = if let Some(base) = base {
                let mut args = vec![
                    "diff",
                    "--name-only",
                    "-z",
                    "--no-renames",
                    "--no-ext-diff",
                    "--no-textconv",
                ];
                if to_index {
                    args.push("--cached");
                }
                args.extend([base.as_str(), "--"]);
                self.inspect(&args)?
            } else {
                self.inspect(&["ls-files", "-z"])?
            };
            let mut protected: HashSet<_> = differences.split_terminator('\0').collect();
            protected.extend(
                state
                    .files
                    .iter()
                    .filter(|file| {
                        !to_index
                            || file.view.unmerged
                            || !matches!(file.view.index_status, '.' | '?')
                    })
                    .map(|file| file.view.path.as_str()),
            );
            let mut incoming = Vec::new();
            let mut touched: Vec<_> = changes
                .paths()
                .zip(selected)
                .filter_map(|(path, &restore)| restore.then_some(path))
                .collect();
            let old_paths = self.apply_saved_patch(&patch, &["--reverse", "--numstat", "-z"])?;
            for row in old_paths
                .split(|byte| *byte == 0)
                .filter(|row| !row.is_empty())
            {
                let name = row
                    .splitn(3, |byte| *byte == b'\t')
                    .nth(2)
                    .ok_or_else(invalid)?;
                touched.push(std::str::from_utf8(name).map_err(|_| invalid())?);
            }
            let protected = protected
                .into_iter()
                .map(|path| crate::discovery::comparison_path(path.as_bytes()))
                .collect::<Vec<_>>();
            for path in touched {
                let target = crate::discovery::comparison_path(path.as_bytes());
                if protected
                    .iter()
                    .any(|local| target.starts_with(local) || local.starts_with(&target))
                {
                    return Err(CommandError::new(
                        "stale_selection",
                        format!("「{path}」已偏离补丁基准，请先比较本地内容。"),
                    ));
                }
                incoming.extend_from_slice(path.as_bytes());
                incoming.push(0);
            }
            if !to_index {
                self.check_local_paths(&self.root, || Ok(incoming))?;
                self.apply_saved_patch(&patch, &["--check", "--index"])?;
            }
        }
        diff.active = None;
        if to_index {
            self.apply_saved_patch(&patch, &["--cached", "--check"])?;
            self.apply_saved_patch(&patch, &["--cached"])?;
        } else {
            self.apply_saved_patch(&patch, &["--check"])?;
            self.apply_saved_patch(&patch, &[])?;
        }
        Ok(())
    }
}
