mod conflict;
mod paths;
mod rewrite;

use std::ffi::OsStr;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{ErrorKind, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Output;

use crate::git::{ObjectView, io_failed, line, run};
use crate::status::WorktreeState;
use crate::{CommandError, GitRequest, HeadState, WorktreeSession};

pub use conflict::{ConflictChoice, ConflictFile, ConflictKind};
pub use rewrite::{
    FileRewrite, FileRewriteAction, FileRewritePlan, RebaseEntry, RebasePlan, TodoAction,
};

#[derive(Clone, Debug)]
pub enum IntegrationAction {
    Merge {
        target: String,
        mode: MergeMode,
    },
    Rebase {
        target: String,
        options: RebaseOptions,
    },
    CherryPick(String),
    Revert(String),
    ReplayMerge {
        target: String,
        mainline: String,
        revert: bool,
    },
}

#[derive(Clone, Debug)]
pub struct RebaseOptions {
    pub onto: Option<String>,
    pub rebase_merges: bool,
    pub keep_empty: bool,
}

impl Default for RebaseOptions {
    fn default() -> Self {
        Self {
            onto: None,
            rebase_merges: false,
            keep_empty: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeMode {
    Default,
    NoFf,
    FfOnly,
    Squash,
    NoCommit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
    Keep,
}

#[derive(Clone, Debug)]
pub struct ResetPlan {
    pub target_oid: String,
    pub mode: ResetMode,
    target: String,
    worktree_id: String,
    head: HeadState,
    changes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationKind {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationStep {
    Continue,
    Skip,
    Abort,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitOperation {
    pub kind: OperationKind,
    pub conflicted: bool,
    pub message: Option<String>,
    worktree_id: String,
    head: HeadState,
    marker: u64,
    position: Vec<u8>,
    changes: u64,
    comment_prefix: Option<String>,
}

fn unavailable(message: &str) -> CommandError {
    CommandError::new("action_unavailable", message)
}

fn stale() -> CommandError {
    CommandError::new("stale_selection", "Git 状态已变化，请刷新后重试。")
}

fn operation_message(text: &str) -> &str {
    let message = text.trim_end();
    let Some((body, footer)) = message.rsplit_once("\n\n") else {
        return message;
    };
    let Some((title, paths)) = footer.split_once('\n') else {
        return message;
    };
    let Some(prefix) = title.strip_suffix(" Conflicts:") else {
        return message;
    };
    if !prefix.is_empty()
        && paths.lines().all(|line| {
            line.strip_prefix(prefix)
                .is_some_and(|path| path.starts_with('\t'))
        })
    {
        body.trim_end()
    } else {
        message
    }
}

fn checked(output: Output) -> Result<Vec<u8>, CommandError> {
    if !output.status.success() {
        return Err(CommandError::from_git(
            "git_failed",
            "Git 操作未完成。",
            &output,
        ));
    }
    Ok(output.stdout)
}

fn hash_file(path: &Path, digest: &mut DefaultHasher) -> Result<(), CommandError> {
    path.hash(digest);
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(io_failed(error)),
    };
    metadata.mode().hash(digest);
    if metadata.is_symlink() {
        fs::read_link(path).map_err(io_failed)?.hash(digest);
    } else if metadata.is_file() {
        metadata.len().hash(digest);
        let mut file = fs::File::open(path).map_err(io_failed)?;
        let mut buffer = [0; 16384];
        loop {
            let count = file.read(&mut buffer).map_err(io_failed)?;
            if count == 0 {
                break;
            }
            digest.write(&buffer[..count]);
        }
    }
    Ok(())
}

impl WorktreeSession {
    fn pending_changes(
        &self,
        state: &WorktreeState,
        todo: Option<&Path>,
    ) -> Result<u64, CommandError> {
        let mut digest = DefaultHasher::new();
        self.integration_git(&["ls-files", "--stage", "-z"])?
            .hash(&mut digest);
        for file in &state.files {
            if file.view.unmerged || !matches!(file.view.worktree_status, '.' | '?') {
                hash_file(&self.root.join(&file.path), &mut digest)?;
            }
        }
        if let Some(todo) = todo {
            hash_file(todo, &mut digest)?;
        }
        Ok(digest.finish())
    }

    fn integration_git(&self, args: &[&str]) -> Result<Vec<u8>, CommandError> {
        checked(run(self.git.as_ref(), Some(&self.root), args)?)
    }

    fn integration_write(&self, args: &[&str], editor: &str) -> Result<(), CommandError> {
        let args = args.iter().map(OsStr::new).collect::<Vec<_>>();
        self.ensure_open()?;
        checked(self.git.run(GitRequest {
            root: Some(&self.root),
            args: &args,
            input: None,
            editor: Some(OsStr::new(editor)),
        })?)?;
        Ok(())
    }

    pub fn integrate(
        &self,
        expected_head: &HeadState,
        action: IntegrationAction,
    ) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        diff.active = None;
        self.integrate_at(expected_head, action)
    }

    pub(crate) fn integrate_at(
        &self,
        expected_head: &HeadState,
        action: IntegrationAction,
    ) -> Result<(), CommandError> {
        self.ensure_open()?;
        let state = self.read_state()?;
        self.ensure_idle(&state, expected_head)?;
        let target = match &action {
            IntegrationAction::Merge { target, .. }
            | IntegrationAction::Rebase { target, .. }
            | IntegrationAction::ReplayMerge { target, .. }
            | IntegrationAction::CherryPick(target)
            | IntegrationAction::Revert(target) => target,
        };
        let resolved = self.integration_target(target)?;
        let oid = resolved.as_str();
        let destination;
        let parent_number;
        let args = match action {
            IntegrationAction::Merge { mode, .. } => {
                self.check_checkout_paths(&self.root, oid, ObjectView::Repository)?;
                let mut args = vec![
                    "merge",
                    "--no-edit",
                    "--no-autostash",
                    "--no-overwrite-ignore",
                ];
                match mode {
                    MergeMode::Default => {}
                    MergeMode::NoFf => args.push("--no-ff"),
                    MergeMode::FfOnly => args.push("--ff-only"),
                    MergeMode::Squash => args.push("--squash"),
                    MergeMode::NoCommit => args.extend(["--no-ff", "--no-commit"]),
                }
                args.push(oid);
                args
            }
            IntegrationAction::Rebase { options, .. } => {
                destination = options
                    .onto
                    .as_deref()
                    .map(|target| self.integration_target(target))
                    .transpose()?;
                let onto = destination.as_deref().unwrap_or(oid);
                self.check_checkout_paths(&self.root, onto, ObjectView::Repository)?;
                self.check_rebase_range(oid, "HEAD")?;
                if let HeadState::Attached { branch, .. } = &state.head
                    && crate::protected_branch(branch)
                {
                    let local = self.inspect(&[
                        "--no-replace-objects",
                        "rev-list",
                        "--first-parent",
                        "--reverse",
                        &format!("{onto}..HEAD"),
                        "--",
                    ])?;
                    if let Some(first) = local.lines().next() {
                        self.check_rewrite_target(&state.head, first)?;
                    }
                }
                let mut args = vec![
                    "rebase",
                    "--no-autostash",
                    "--no-update-refs",
                    "--no-fork-point",
                ];
                args.push(if options.rebase_merges {
                    "--rebase-merges"
                } else {
                    "--no-rebase-merges"
                });
                args.push(if options.keep_empty {
                    "--keep-empty"
                } else {
                    "--no-keep-empty"
                });
                if destination.is_some() {
                    args.extend(["--onto", onto]);
                }
                args.push(oid);
                args
            }
            IntegrationAction::ReplayMerge {
                mainline, revert, ..
            } => {
                let parents = self.commit_parents(oid)?;
                let index = parents
                    .iter()
                    .position(|id| *id == mainline)
                    .filter(|_| parents.len() > 1)
                    .ok_or_else(stale)?;
                let (before, after) = if revert {
                    (oid, mainline.as_str())
                } else {
                    (mainline.as_str(), oid)
                };
                self.check_local_paths(&self.root, || {
                    self.integration_git(&[
                        "diff",
                        "--no-renames",
                        "--name-only",
                        "-z",
                        "--diff-filter=ACMRT",
                        "--no-ext-diff",
                        "--no-textconv",
                        before,
                        after,
                        "--",
                    ])
                })?;
                parent_number = (index + 1).to_string();
                if revert {
                    vec!["revert", "--no-edit", "-m", &parent_number, oid]
                } else {
                    vec!["cherry-pick", "-m", &parent_number, oid]
                }
            }
            IntegrationAction::CherryPick(_) => {
                self.check_replayed_commits(oid, false, ObjectView::Repository)?;
                vec!["cherry-pick", oid]
            }
            IntegrationAction::Revert(_) => {
                self.check_replayed_commits(oid, true, ObjectView::Repository)?;
                vec!["revert", "--no-edit", oid]
            }
        };
        self.integration_write(&args, "/usr/bin/true")
    }

    fn integration_target(&self, target: &str) -> Result<String, CommandError> {
        if target.trim().is_empty() || target.contains('\0') {
            return Err(CommandError::new(
                "invalid_request",
                "请选择目标提交或分支。",
            ));
        }
        let revision = format!("{target}^{{commit}}");
        let resolved =
            self.integration_git(&["rev-parse", "--verify", "--end-of-options", &revision])?;
        let oid = std::str::from_utf8(line(&resolved)).map_err(|_| stale())?;
        Ok(oid.to_owned())
    }

    pub fn prepare_reset(
        &self,
        expected_head: &HeadState,
        target: &str,
        mode: ResetMode,
    ) -> Result<ResetPlan, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        self.ensure_idle(&state, expected_head)?;
        Ok(ResetPlan {
            target_oid: self.integration_target(target)?,
            mode,
            target: target.to_owned(),
            worktree_id: self.id.clone(),
            changes: self.pending_changes(&state, None)?,
            head: state.head,
        })
    }

    pub fn reset(&self, plan: &ResetPlan) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        self.ensure_idle(&state, &plan.head)?;
        if self.id != plan.worktree_id
            || self.integration_target(&plan.target)? != plan.target_oid
            || self.pending_changes(&state, None)? != plan.changes
        {
            return Err(stale());
        }
        if matches!(plan.mode, ResetMode::Hard | ResetMode::Keep) {
            self.check_checkout_paths(&self.root, &plan.target_oid, ObjectView::Repository)?;
        }
        let option = match plan.mode {
            ResetMode::Soft => "--soft",
            ResetMode::Mixed => "--mixed",
            ResetMode::Hard => "--hard",
            ResetMode::Keep => "--keep",
        };
        diff.active = None;
        self.integration_write(&["reset", option, &plan.target_oid, "--"], "/usr/bin/true")
    }

    fn ensure_idle(&self, state: &WorktreeState, expected: &HeadState) -> Result<(), CommandError> {
        if &state.head != expected {
            return Err(stale());
        }
        if state.files.iter().any(|file| file.view.unmerged)
            || self.current_operation(state)?.is_some()
        {
            return Err(unavailable("请先完成当前 Git 操作或解决冲突。"));
        }
        Ok(())
    }

    pub fn read_operation(&self) -> Result<Option<GitOperation>, CommandError> {
        let _guard = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        self.current_operation(&self.read_state()?)
    }

    pub(crate) fn current_operation(
        &self,
        state: &WorktreeState,
    ) -> Result<Option<GitOperation>, CommandError> {
        let git_dir = self.integration_git(&["rev-parse", "--absolute-git-dir"])?;
        let dir = Path::new(OsStr::from_bytes(line(&git_dir)));
        for name in [
            "rebase-merge",
            "rebase-apply",
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "sequencer/todo",
        ] {
            let path = dir.join(name);
            let metadata = match fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(io_failed(error)),
            };
            let (kind, position) = match name {
                "rebase-merge" | "rebase-apply" => {
                    let step = if name == "rebase-merge" {
                        "msgnum"
                    } else {
                        if path.join("applying").try_exists().map_err(io_failed)? {
                            return Err(unavailable("请在终端完成当前 git am 操作。"));
                        }
                        "next"
                    };
                    let position = match fs::read(path.join(step)) {
                        Ok(position) => position,
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                        Err(error) => return Err(io_failed(error)),
                    };
                    (OperationKind::Rebase, position)
                }
                _ => {
                    let data = fs::read(&path).map_err(io_failed)?;
                    let kind = match name {
                        "MERGE_HEAD" => OperationKind::Merge,
                        "CHERRY_PICK_HEAD" => OperationKind::CherryPick,
                        "REVERT_HEAD" => OperationKind::Revert,
                        _ if data.starts_with(b"pick ") => OperationKind::CherryPick,
                        _ if data.starts_with(b"revert ") => OperationKind::Revert,
                        _ => return Err(unavailable("请在终端完成当前 Git 序列操作。")),
                    };
                    (kind, data)
                }
            };
            let todo = match kind {
                OperationKind::Rebase => Some(path.join("git-rebase-todo")),
                OperationKind::CherryPick | OperationKind::Revert => {
                    Some(dir.join("sequencer/todo"))
                }
                OperationKind::Merge => None,
            };
            let comment_prefix = if name == "rebase-merge" {
                match fs::read_to_string(path.join("bushlark-comment")) {
                    Ok(prefix) => Some(prefix),
                    Err(error) if error.kind() == ErrorKind::NotFound => None,
                    Err(error) => return Err(io_failed(error)),
                }
            } else {
                None
            };
            let message = if kind == OperationKind::Rebase {
                None
            } else {
                let path = dir.join("MERGE_MSG");
                match fs::symlink_metadata(&path) {
                    Ok(meta) if meta.is_file() && meta.len() <= 1024 * 1024 => {
                        let text = fs::read(path).map_err(io_failed)?;
                        let text = String::from_utf8_lossy(&text);
                        Some(operation_message(&text).to_owned())
                    }
                    Ok(_) => None,
                    Err(error) if error.kind() == ErrorKind::NotFound => None,
                    Err(error) => return Err(io_failed(error)),
                }
            };
            return Ok(Some(GitOperation {
                kind,
                message,
                conflicted: state.files.iter().any(|file| file.view.unmerged),
                worktree_id: self.id.clone(),
                head: state.head.clone(),
                marker: metadata.ino(),
                position,
                changes: self.pending_changes(state, todo.as_deref())?,
                comment_prefix,
            }));
        }
        Ok(None)
    }

    pub fn resume_operation(
        &self,
        expected: &GitOperation,
        step: OperationStep,
    ) -> Result<(), CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        if self.current_operation(&self.read_state()?)?.as_ref() != Some(expected) {
            return Err(stale());
        }
        let command = match expected.kind {
            OperationKind::Merge => "merge",
            OperationKind::Rebase => "rebase",
            OperationKind::CherryPick => "cherry-pick",
            OperationKind::Revert => "revert",
        };
        let option = match step {
            OperationStep::Continue if expected.conflicted => {
                return Err(unavailable("请先解决所有冲突。"));
            }
            OperationStep::Continue => "--continue",
            OperationStep::Skip if expected.kind == OperationKind::Merge => {
                return Err(unavailable("合并不支持跳过。"));
            }
            OperationStep::Skip => "--skip",
            OperationStep::Abort => "--abort",
        };
        self.check_recovery_paths(expected.kind, step)?;
        diff.active = None;
        if let Some(prefix) = &expected.comment_prefix {
            let comment = format!("core.commentString={prefix}");
            self.integration_write(&["-c", &comment, command, option], rewrite::MESSAGE_EDITOR)
        } else {
            self.integration_write(&[command, option], "/usr/bin/true")
        }
    }
}
