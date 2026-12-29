mod checks;

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::diff::read_patch;
use crate::git::{exact_pathspec, io_failed, line};
use crate::selection::selected_patch;
use crate::status::{FileEntry, WorktreeState, read_head};
use crate::{
    ChangedFile, CommandError, FileDiff, GitOperation, GitRequest, HeadState, WorktreeSession,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeAction {
    Stage,
    Unstage,
    Discard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeSelection {
    Hunk(usize),
    /// Inclusive, one-based source lines. The old side selects deletions.
    Lines {
        old: bool,
        start: usize,
        end: usize,
    },
}

#[derive(Clone, Debug)]
pub struct DiscardPreview {
    pub paths: Vec<String>,
    worktree_id: String,
    files: Vec<(String, Vec<u8>)>,
}

#[derive(Clone, Debug)]
pub struct FilePart {
    pub diff: Arc<FileDiff>,
    pub staged: bool,
    pub selections: Vec<ChangeSelection>,
}

#[derive(Clone, Debug)]
pub enum CommitSource {
    Index,
    /// File IDs. For a partially staged file, only the staged changes are included.
    Selected(Vec<String>),
    /// A file can be selected whole or in parts from one side of its preview.
    Partial {
        files: Vec<String>,
        parts: Vec<FilePart>,
    },
    /// Amend only the message, leaving the current index out of the commit.
    MessageOnly,
}

#[derive(Clone, Debug)]
pub struct CommitOptions {
    pub source: CommitSource,
    pub message: String,
    pub amend: bool,
    pub signoff: bool,
    pub author: Option<String>,
    pub checks: CommitChecks,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CommitChecks {
    pub sign: bool,
    pub skip_hooks: bool,
    pub whitespace: bool,
    pub todos: bool,
}

#[derive(Clone, Debug)]
pub struct CommitPlan {
    options: CommitOptions,
    state: CommitState,
    selected_tree: Option<Vec<u8>>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CommitState {
    worktree_id: String,
    head: HeadState,
    operation: Option<GitOperation>,
    index_tree: Vec<u8>,
    files: Vec<ChangedFile>,
}

impl CommitSource {
    fn includes(&self, file: &ChangedFile) -> bool {
        match self {
            Self::Index => !matches!(file.index_status, '.' | '?'),
            Self::Selected(ids) => ids.contains(&file.id),
            Self::Partial { files, parts } => {
                files.contains(&file.id) || parts.iter().any(|part| part.diff.file_id == file.id)
            }
            Self::MessageOnly => false,
        }
    }
}

fn stale() -> CommandError {
    CommandError::new("stale_selection", "改动已变化，请刷新后重新选择。")
}

fn selected_file<'a>(state: &'a WorktreeState, id: &str) -> Result<&'a FileEntry, CommandError> {
    let file = state.file(id).ok_or_else(stale)?;
    if file.view.unmerged {
        return Err(CommandError::new(
            "action_unavailable",
            "请先解决文件冲突。",
        ));
    }
    Ok(file)
}

fn selected_files<'a>(
    state: &'a WorktreeState,
    ids: &[String],
) -> Result<Vec<&'a FileEntry>, CommandError> {
    if ids.is_empty() {
        return Err(CommandError::new("invalid_request", "请选择文件。"));
    }
    let mut selected = HashSet::new();
    let mut files = Vec::with_capacity(ids.len());
    for id in ids {
        let file = selected_file(state, id)?;
        if !selected.insert(&file.path) {
            return Err(stale());
        }
        files.push(file);
    }
    Ok(files)
}

fn file_paths(file: &FileEntry, status: char) -> impl Iterator<Item = &Path> {
    let original = file.renamed_from.as_deref().filter(|_| status == 'R');
    std::iter::once(Path::new(&file.path)).chain(original.map(Path::new))
}

fn add_paths(paths: &mut Vec<u8>, file: &FileEntry, status: char) {
    for path in file_paths(file, status) {
        paths.extend_from_slice(exact_pathspec(path.as_os_str()).as_bytes());
        paths.push(0);
    }
}

fn has_staged_change(file: &FileEntry) -> bool {
    !matches!(file.view.index_status, '.' | '?')
}

// Git's index cannot contain both "f" and "f/x". Even an exact pathspec for one
// can evict the other when a file and directory swap places.
fn check_path_conflicts(
    state: &WorktreeState,
    file: &FileEntry,
    status: char,
    selected: &[String],
) -> Result<(), CommandError> {
    for other in &state.files {
        if other.view.id == file.view.id || other.view.index_status == '?' {
            continue;
        }
        let overlaps = file_paths(file, status).any(|path| {
            file_paths(other, other.view.index_status)
                .any(|other| path.starts_with(other) || other.starts_with(path))
        });
        if !overlaps
            || (has_staged_change(file) == has_staged_change(other)
                && selected.contains(&other.view.id))
        {
            continue;
        }
        return Err(CommandError::new(
            "action_unavailable",
            format!(
                "此操作会影响其他路径的改动，请先处理「{}」。",
                other.view.path
            ),
        ));
    }
    Ok(())
}

impl WorktreeSession {
    fn record_operation<T>(
        &self,
        operation: impl FnOnce(&WorktreeState) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        self.ensure_open()?;
        let result = operation(&state);
        diff.active = None;
        result
    }

    fn record_output(
        &self,
        index: Option<&Path>,
        args: &[&str],
        input: Option<&[u8]>,
    ) -> Result<std::process::Output, CommandError> {
        let args = args.iter().map(OsStr::new).collect::<Vec<_>>();
        let request = GitRequest {
            root: Some(&self.root),
            args: &args,
            input,
            editor: None,
        };
        match index {
            Some(index) => self.git.run_with_index(request, index),
            None => self.git.run(request),
        }
    }

    pub(crate) fn record_git(
        &self,
        index: Option<&Path>,
        args: &[&str],
        input: Option<&[u8]>,
    ) -> Result<Vec<u8>, CommandError> {
        let output = self.record_output(index, args, input)?;
        if !output.status.success() {
            return Err(CommandError::from_git(
                "git_failed",
                "Git 操作失败。",
                &output,
            ));
        }
        Ok(output.stdout)
    }

    pub fn update_all(&self, action: ChangeAction) -> Result<(), CommandError> {
        self.record_operation(|state| {
            if state.files.iter().any(|file| file.view.unmerged) {
                return Err(CommandError::new(
                    "action_unavailable",
                    "请先解决文件冲突。",
                ));
            }
            let args = match action {
                ChangeAction::Stage => ["add", "-A", "--", "."],
                ChangeAction::Unstage => ["reset", "-q", "--", "."],
                ChangeAction::Discard => return Err(stale()),
            };
            self.record_git(None, &args, None)?;
            Ok(())
        })
    }

    pub fn update_file(&self, action: ChangeAction, file_id: &str) -> Result<(), CommandError> {
        self.update_files(action, &[file_id.to_owned()])
    }

    pub fn update_files(&self, action: ChangeAction, ids: &[String]) -> Result<(), CommandError> {
        let args = match action {
            ChangeAction::Stage => ["add", "-A"],
            ChangeAction::Unstage => ["reset", "-q"],
            ChangeAction::Discard => return Err(stale()),
        };
        self.record_operation(|state| {
            let mut paths = Vec::new();
            for file in selected_files(state, ids)? {
                let status = if action == ChangeAction::Stage {
                    file.view.worktree_status
                } else {
                    file.view.index_status
                };
                if status == '.' || (action == ChangeAction::Unstage && status == '?') {
                    return Err(stale());
                }
                check_path_conflicts(state, file, status, ids)?;
                add_paths(&mut paths, file, status);
            }
            self.ensure_open()?;
            self.record_paths(None, &args, &paths)
        })
    }

    fn record_paths(
        &self,
        index: Option<&Path>,
        args: &[&str],
        paths: &[u8],
    ) -> Result<(), CommandError> {
        let mut args = args.to_vec();
        args.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        self.record_git(index, &args, Some(paths))?;
        Ok(())
    }

    fn checked_patch(
        &self,
        file: &FileEntry,
        diff: &FileDiff,
        staged: bool,
    ) -> Result<Vec<u8>, CommandError> {
        if diff.worktree_id != self.id {
            return Err(stale());
        }
        let preview = if staged {
            &diff.staged_text
        } else {
            &diff.unstaged_text
        };
        let current = read_patch(self.git.as_ref(), &self.root, file, staged)?;
        if current.is_empty() || current != preview.as_bytes() {
            return Err(stale());
        }
        Ok(current)
    }

    fn discard_patch(&self, file: &FileEntry) -> Result<Vec<u8>, CommandError> {
        if !matches!(file.view.worktree_status, 'M' | 'D' | 'T') {
            return Err(CommandError::new(
                "action_unavailable",
                "只能还原已跟踪文件的未暂存改动。",
            ));
        }
        let mut path = self.root.clone();
        let mut parts = Path::new(&file.path).components().peekable();
        while let Some(part) = parts.next() {
            path.push(part);
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
                Err(error) => return Err(io_failed(error)),
            };
            let blocked = if parts.peek().is_some() {
                !metadata.is_dir()
            } else {
                metadata.is_dir()
            };
            if blocked {
                return Err(CommandError::new(
                    "action_unavailable",
                    "文件与目录类型已变化，请先移走占用路径的内容。",
                ));
            }
        }
        let patch = read_patch(self.git.as_ref(), &self.root, file, false)?;
        if patch.is_empty() {
            return Err(stale());
        }
        Ok(patch)
    }

    pub fn preview_discard(&self, ids: &[String]) -> Result<DiscardPreview, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        let mut paths = Vec::new();
        let mut files = Vec::new();
        for file in selected_files(&state, ids)? {
            paths.push(file.view.path.clone());
            files.push((file.view.id.clone(), self.discard_patch(file)?));
        }
        Ok(DiscardPreview {
            paths,
            worktree_id: self.id.clone(),
            files,
        })
    }

    pub fn discard_file(&self, diff: &FileDiff) -> Result<(), CommandError> {
        self.discard_checked(
            &diff.worktree_id,
            [(diff.file_id.as_str(), diff.unstaged_text.as_bytes())],
        )
    }

    pub fn discard_files(&self, preview: &DiscardPreview) -> Result<(), CommandError> {
        let files = preview
            .files
            .iter()
            .map(|(id, patch)| (id.as_str(), patch.as_slice()));
        self.discard_checked(&preview.worktree_id, files)
    }

    fn discard_checked<'a>(
        &self,
        worktree_id: &str,
        files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) -> Result<(), CommandError> {
        self.record_operation(|state| {
            if worktree_id != self.id {
                return Err(stale());
            }
            let mut patch = Vec::new();
            for (id, expected) in files {
                let file = selected_file(state, id)?;
                let current = self.discard_patch(file)?;
                if current != expected {
                    return Err(stale());
                }
                patch.extend_from_slice(&current);
            }
            self.ensure_open()?;
            self.record_git(
                None,
                &["apply", "--reverse", "--whitespace=nowarn"],
                Some(&patch),
            )?;
            Ok(())
        })
    }

    pub fn apply_selection(
        &self,
        action: ChangeAction,
        diff: &FileDiff,
        selection: ChangeSelection,
    ) -> Result<(), CommandError> {
        self.apply_selections(action, diff, &[selection])
    }

    pub fn apply_selections(
        &self,
        action: ChangeAction,
        diff: &FileDiff,
        selections: &[ChangeSelection],
    ) -> Result<(), CommandError> {
        self.record_operation(|state| {
            let file = selected_file(state, &diff.file_id)?;
            let staged = action == ChangeAction::Unstage;
            let supported = if staged {
                diff.can_unstage
            } else {
                file.can_stage
            };
            if !supported {
                return Err(stale());
            }
            let current = self.checked_patch(file, diff, staged)?;
            let reverse = action != ChangeAction::Stage;
            let patch = selected_patch(&current, selections, reverse, &[])?;
            let mut args = vec!["apply", "--whitespace=nowarn"];
            if action != ChangeAction::Discard {
                args.push("--cached");
            }
            if reverse {
                args.push("--reverse");
            }
            args.push("--check");
            self.record_git(None, &args, Some(&patch))?;
            args.pop();
            self.ensure_open()?;
            self.record_git(None, &args, Some(&patch))?;
            Ok(())
        })
    }

    pub fn save_index_text(&self, preview: &FileDiff, text: &str) -> Result<(), CommandError> {
        self.record_operation(|state| {
            let file = selected_file(state, &preview.file_id)?;
            if preview.worktree_id != self.id
                || preview.text_layers().is_none()
                || text.contains('\0')
                || file
                    .versions
                    .as_ref()
                    .is_none_or(|v| v.index_mode != preview.index_mode)
            {
                return Err(stale());
            }
            for (staged, expected) in [
                (true, &preview.staged_text),
                (false, &preview.unstaged_text),
            ] {
                if read_patch(self.git.as_ref(), &self.root, file, staged)? != expected.as_bytes() {
                    return Err(stale());
                }
            }
            let oid = self.record_git(
                None,
                &["hash-object", "-w", "--no-filters", "--stdin"],
                Some(text.as_bytes()),
            )?;
            let mut entry = format!("{:o} ", preview.index_mode).into_bytes();
            entry.extend_from_slice(line(&oid));
            entry.push(b'\t');
            entry.extend_from_slice(file.path.as_bytes());
            entry.push(0);
            self.ensure_open()?;
            self.record_git(None, &["update-index", "-z", "--index-info"], Some(&entry))?;
            Ok(())
        })
    }

    pub fn prepare_commit(
        &self,
        options: CommitOptions,
        expected_head: &HeadState,
        expected_files: &[ChangedFile],
    ) -> Result<CommitPlan, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let current = self.read_state()?;
        if &current.head != expected_head {
            return Err(stale());
        }
        let state = self.commit_state(&current, &options.source)?;
        let displayed = expected_files
            .iter()
            .filter(|file| options.source.includes(file));
        if !displayed.eq(&state.files) {
            return Err(stale());
        }
        let partial = self.commit_index(&current, &state, &options)?;
        let index = partial.as_ref().map(|part| part.index.as_path());
        let warnings = self.check_commit_contents(index, &options)?;
        let selected_tree = partial.map(|part| part.commit_tree.clone());
        Ok(CommitPlan {
            options,
            state,
            selected_tree,
            warnings,
        })
    }

    fn commit_state(
        &self,
        current: &WorktreeState,
        source: &CommitSource,
    ) -> Result<CommitState, CommandError> {
        if current.files.iter().any(|f| f.view.unmerged) {
            return Err(CommandError::new(
                "action_unavailable",
                "请先解决文件冲突。",
            ));
        }
        let files = current
            .files
            .iter()
            .map(|f| &f.view)
            .filter(|file| source.includes(file))
            .cloned()
            .collect();
        Ok(CommitState {
            worktree_id: self.id.clone(),
            head: current.head.clone(),
            operation: self.current_operation(current)?,
            index_tree: self.record_git(None, &["write-tree"], None)?,
            files,
        })
    }

    fn commit_index(
        &self,
        current: &WorktreeState,
        state: &CommitState,
        options: &CommitOptions,
    ) -> Result<Option<SelectedIndex>, CommandError> {
        if options.message.trim().is_empty() {
            return Err(CommandError::new("invalid_request", "请输入提交说明。"));
        }
        if options.amend
            && let Some(oid) = state.head.oid()
        {
            self.check_rewrite_target(&state.head, oid)?;
        }
        let (files, parts) = match &options.source {
            CommitSource::Index
                if state.files.is_empty() && !options.amend && state.operation.is_none() =>
            {
                return Err(CommandError::new(
                    "invalid_request",
                    "请先暂存要提交的改动。",
                ));
            }
            CommitSource::Index => return Ok(None),
            CommitSource::MessageOnly if options.amend => return Ok(None),
            CommitSource::MessageOnly => {
                return Err(CommandError::new(
                    "invalid_request",
                    "仅修改说明需要选择修订提交。",
                ));
            }
            CommitSource::Selected(ids) => (ids.as_slice(), &[][..]),
            CommitSource::Partial { files, parts } => (files.as_slice(), parts.as_slice()),
        };
        if state.operation.is_some() {
            return Err(CommandError::new(
                "action_unavailable",
                "请先完成当前 Git 操作，或提交整个暂存区。",
            ));
        }
        self.prepare_selected(current, files, parts, &state.index_tree)
            .map(Some)
    }

    pub fn commit_prepared(&self, plan: CommitPlan) -> Result<String, CommandError> {
        self.commit_checked(&plan.options, Some(&plan))
    }

    pub fn commit(&self, options: CommitOptions) -> Result<String, CommandError> {
        self.commit_checked(&options, None)
    }

    fn commit_checked(
        &self,
        options: &CommitOptions,
        expected: Option<&CommitPlan>,
    ) -> Result<String, CommandError> {
        self.record_operation(|state| {
            let current = self.commit_state(state, &options.source)?;
            if expected.is_some_and(|plan| plan.state != current) {
                return Err(stale());
            }
            let partial = self.commit_index(state, &current, options)?;
            let tree = partial.as_ref().map(|index| &index.commit_tree);
            if expected.is_some_and(|plan| plan.selected_tree.as_ref() != tree) {
                return Err(stale());
            }
            let index = partial.as_ref().map(|p| p.index.as_path());
            if expected.is_none() {
                let warnings = self.check_commit_contents(index, options)?;
                if !warnings.is_empty() {
                    return Err(CommandError::new("commit_checks", warnings.join("\n")));
                }
            }
            let mut args = vec!["commit", "-F", "-"];
            if matches!(options.source, CommitSource::MessageOnly) {
                args.push("--only");
            }
            if options.amend {
                args.push("--amend");
            }
            if options.signoff {
                args.push("--signoff");
            }
            if options.checks.sign {
                args.push("--gpg-sign");
            }
            if options.checks.skip_hooks {
                args.push("--no-verify");
            }
            if let Some(author) = options.author.as_deref() {
                args.push("--author");
                args.push(author);
            }
            if self.record_git(None, &["write-tree"], None)? != current.index_tree
                || self.current_operation(state)? != current.operation
                || read_head(self.git.as_ref(), &self.root)? != state.head
            {
                return Err(stale());
            }
            self.ensure_open()?;
            let attempt = self.record_git(index, &args, Some(options.message.as_bytes()));
            let head = read_head(self.git.as_ref(), &self.root).map_err(needs_review)?;
            if let Err(error) = attempt {
                return Err(if head == state.head {
                    error
                } else {
                    needs_review(error)
                });
            }
            let oid = head.oid().ok_or_else(|| needs_review(stale()))?;
            if let Some(partial) = partial {
                self.finish_selected(&partial, oid).map_err(needs_review)?;
            }
            Ok(oid.to_owned())
        })
    }

    fn prepare_selected(
        &self,
        state: &WorktreeState,
        ids: &[String],
        parts: &[FilePart],
        index_tree: &[u8],
    ) -> Result<SelectedIndex, CommandError> {
        if ids.is_empty() && parts.is_empty() {
            return Err(CommandError::new("invalid_request", "请选择要提交的文件。"));
        }
        let dir = self.record_git(None, &["rev-parse", "--absolute-git-dir"], None)?;
        let git_dir = Path::new(OsStr::from_bytes(line(&dir)));
        let mut staged = Vec::new();
        let mut working = Vec::new();
        let mut selected = HashSet::new();
        for id in ids {
            let file = selected_file(state, id)?;
            if !selected.insert(&file.path) {
                return Err(stale());
            }
            let (paths, status) = if has_staged_change(file) {
                (&mut staged, file.view.index_status)
            } else {
                (&mut working, file.view.worktree_status)
            };
            check_path_conflicts(state, file, status, ids)?;
            add_paths(paths, file, status);
        }
        let mut commit_patch = Vec::new();
        let mut index_patch = Vec::new();
        let mut partial_paths = Vec::new();
        for part in parts {
            let diff = &part.diff;
            let file = selected_file(state, &diff.file_id)?;
            if !selected.insert(&file.path) {
                return Err(stale());
            }
            check_path_conflicts(state, file, file.view.index_status, &[])?;
            let patch = self.checked_patch(file, diff, part.staged)?;
            let other = read_patch(self.git.as_ref(), &self.root, file, !part.staged)?;
            if part.staged {
                if !diff.can_unstage || other != diff.unstaged_text.as_bytes() {
                    return Err(stale());
                }
                commit_patch.extend(selected_patch(&patch, &part.selections, false, &[])?);
            } else {
                if !file.can_stage || other != diff.staged_text.as_bytes() {
                    return Err(stale());
                }
                if has_staged_change(file) && !diff.can_unstage {
                    return Err(CommandError::new(
                        "action_unavailable",
                        "无法将此改动与已暂存的文件变更分开。",
                    ));
                }
                commit_patch.extend(selected_patch(&patch, &part.selections, false, &other)?);
                add_paths(&mut partial_paths, file, file.view.worktree_status);
                index_patch.extend(selected_patch(&patch, &part.selections, false, &[])?);
            }
        }
        let mut partial = SelectedIndex::new(git_dir, index_tree.to_vec(), working)?;
        let index = Some(partial.index.as_path());
        self.record_git(
            index,
            &["read-tree", state.head.oid().unwrap_or("--empty")],
            None,
        )?;
        let source = format!(
            "--source={}",
            String::from_utf8_lossy(line(&partial.original_tree))
        );
        if !staged.is_empty() {
            self.record_paths(index, &["restore", "--staged", &source], &staged)?;
        }
        if !partial.working.is_empty() {
            self.record_paths(index, &["add", "-A"], &partial.working)?;
        }
        let apply = ["apply", "--cached", "--whitespace=nowarn", "-"];
        if !commit_patch.is_empty() {
            self.record_git(index, &apply, Some(&commit_patch))?;
        }
        partial.commit_tree = self.record_git(index, &["write-tree"], None)?;
        if !index_patch.is_empty() {
            self.record_paths(index, &["restore", "--staged", &source], &partial_paths)?;
            self.record_git(index, &apply, Some(&index_patch))?;
            partial.index_tree = Some(self.record_git(index, &["write-tree"], None)?);
            partial.working.extend(partial_paths);
            let commit_tree = String::from_utf8_lossy(line(&partial.commit_tree));
            self.record_git(index, &["read-tree", &commit_tree], None)?;
        }
        Ok(partial)
    }

    fn finish_selected(&self, partial: &SelectedIndex, oid: &str) -> Result<(), CommandError> {
        let tree = self.record_git(None, &["rev-parse", &format!("{oid}^{{tree}}")], None)?;
        if tree != partial.commit_tree {
            return Err(CommandError::new(
                "unexpected_tree",
                "提交内容与所选改动不一致，请检查 Git 钩子。",
            ));
        }
        if !partial.working.is_empty() {
            if self.record_git(None, &["write-tree"], None)? != partial.original_tree {
                return Err(stale());
            }
            let after = partial.index_tree.as_ref().unwrap_or(&partial.commit_tree);
            let source = format!("--source={}", String::from_utf8_lossy(line(after)));
            self.record_paths(None, &["restore", "--staged", &source], &partial.working)?;
        }
        Ok(())
    }
}

fn needs_review(error: CommandError) -> CommandError {
    CommandError::new(
        "commit_needs_review",
        format!("提交可能已生成，请核对 HEAD 和暂存区后再操作。\n{error}"),
    )
}

struct SelectedIndex {
    index: PathBuf,
    original_tree: Vec<u8>,
    commit_tree: Vec<u8>,
    index_tree: Option<Vec<u8>>,
    working: Vec<u8>,
}

impl SelectedIndex {
    fn new(git_dir: &Path, original_tree: Vec<u8>, working: Vec<u8>) -> Result<Self, CommandError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = git_dir.join(format!("bushlark-index-{}-{id}", std::process::id()));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(io_failed)?;
        Ok(Self {
            index: dir.join("index"),
            original_tree,
            commit_tree: Vec::new(),
            index_tree: None,
            working,
        })
    }
}

impl Drop for SelectedIndex {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.index);
        if let Some(dir) = self.index.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}
