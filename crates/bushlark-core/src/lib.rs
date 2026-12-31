mod commit;
mod diff;
mod discovery;
mod documents;
mod git;
mod history;
mod identity;
mod inspect;
mod integration;
mod operations;
mod record;
mod repository;
mod selection;
mod shelf;
mod status;
mod stored;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use commit::{read_commit_files, read_commit_message, read_commit_patch};
use diff::{DiffState, apply_patch, read_patch};
use documents::{read_commit_documents, read_worktree_documents};
use git::{line, run};
use history::{HistorySession, read_refs};
use status::{FileEntry, WorktreeState, open_root, read_head};

pub use commit::{CommitDetails, CommitDiff, CommitFile};
pub use diff::{DiffHunk, DiffSelection, FileDiff, StageHunkOutcome, StageHunkResult};
pub use discovery::SubmoduleInfo;
pub use documents::DiffDocuments;
pub use git::{CommandError, GitRequest, GitRunner, HistoryProcess, SystemGit};
pub use history::{
    BranchHistory, GraphSegment, HistoryFilters, HistoryPage, HistoryRef, HistoryRefKind,
    HistoryRefs, HistoryRow, RowEdge,
};
pub use identity::GitIdentity;
pub use inspect::{
    Annotation, AnnotationRow, CommitIdentity, CompareTarget, FileRevision, SignatureVerification,
    Whitespace, WorkingCopy, align_annotations,
};
pub use integration::{
    ConflictChoice, ConflictFile, ConflictKind, FileRewrite, FileRewriteAction, FileRewritePlan,
    GitOperation, IntegrationAction, MergeMode, OperationKind, OperationStep, RebaseEntry,
    RebaseOptions, RebasePlan, ResetMode, ResetPlan, TodoAction,
};
pub use operations::{
    BranchUpdate, PROJECT_EXCLUDES, PullMode, PushCommit, PushPreview, RemoteInfo, RemoteRefAction,
    RemoteRefPlan, RepositoryInfo, RepositoryOperation, StashEntry, TrackedBranch, UpstreamInfo,
    WorktreeInfo, protected_branch,
};
pub use record::{
    ChangeAction, ChangeSelection, CommitChecks, CommitOptions, CommitPlan, CommitSource,
    DiscardPreview, FilePart,
};
pub use repository::{CloneOptions, clone_repository, clone_with_options, initialize_repository};
pub use shelf::{ShelfEntry, ShelfPreview};
pub use status::{ChangedFile, HeadState, RebaseState, WorktreeSnapshot, WorktreeSummary};
pub use stored::{StoredChanges, StoredSource};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RebaseAction {
    Continue,
    Abort,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RebaseActionOutcome {
    Completed,
    Conflicted,
    Failed,
}

#[derive(Debug, Serialize)]
pub struct RebaseActionResult {
    pub outcome: RebaseActionOutcome,
    pub snapshot: WorktreeSnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CommandError>,
}

pub struct WorktreeSession {
    id: String,
    root: PathBuf,
    git: Arc<dyn GitRunner>,
    closed: AtomicBool,
    history: Mutex<HistoryState>,
    diff: Mutex<DiffState>,
}

#[derive(Default)]
struct HistoryState {
    sequence: u64,
    current: Option<Arc<HistorySession>>,
}

impl WorktreeSession {
    pub fn open(
        worktree_id: String,
        path: &Path,
        git: Arc<dyn GitRunner>,
    ) -> Result<(Self, WorktreeSummary), CommandError> {
        let version = run(git.as_ref(), None, &["--version"])?;
        if !version.status.success() {
            return Err(CommandError::from_git(
                "git_unavailable",
                "无法访问系统 Git。",
                &version,
            ));
        }

        let root = open_root(git.as_ref(), path)?;
        let head = read_head(git.as_ref(), &root)?;
        let summary = WorktreeSummary {
            worktree_id: worktree_id.clone(),
            root_path: root.to_string_lossy().into_owned(),
            git_version: String::from_utf8_lossy(line(&version.stdout)).into_owned(),
            head,
        };
        Ok((
            Self {
                id: worktree_id,
                root,
                git,
                closed: AtomicBool::new(false),
                history: Mutex::new(HistoryState::default()),
                diff: Mutex::new(DiffState::default()),
            },
            summary,
        ))
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        let mut history = self.history.lock().expect("history state lock poisoned");
        cancel_history(&mut history.current);
    }

    pub fn read_history_page(
        &self,
        history_id: Option<&str>,
        ref_id: Option<&str>,
    ) -> Result<HistoryPage, CommandError> {
        self.read_history_page_with_filters(history_id, ref_id, None)
    }

    pub fn read_history_page_with_filters(
        &self,
        history_id: Option<&str>,
        ref_id: Option<&str>,
        filters: Option<&HistoryFilters>,
    ) -> Result<HistoryPage, CommandError> {
        let session = {
            let mut state = self.history.lock().expect("history state lock poisoned");
            self.ensure_open()?;
            match history_id {
                Some(_) if ref_id.is_some() || filters.is_some() => {
                    return Err(CommandError::new(
                        "invalid_request",
                        "只能在读取首批历史时选择分支、标签或筛选条件。",
                    ));
                }
                Some(id) => Arc::clone(current_history(&state, id)?),
                None => {
                    if let Some(filters) = filters {
                        filters.validate()?;
                    }
                    let oid = if let Some(revision) =
                        ref_id.and_then(|id| id.strip_prefix("revision:"))
                    {
                        self.resolve_commit(revision)?
                    } else if let Some(ref_id) = ref_id {
                        read_refs(self.git.as_ref(), &self.root)?
                            .into_iter()
                            .find(|reference| reference.id == ref_id)
                            .ok_or_else(|| {
                                CommandError::new(
                                    "stale_selection",
                                    "分支或标签已变化，请重新选择。",
                                )
                            })?
                            .oid
                    } else {
                        read_head(self.git.as_ref(), &self.root)?
                            .oid()
                            .ok_or_else(|| {
                                CommandError::new("action_unavailable", "当前分支还没有提交。")
                            })?
                            .to_owned()
                    };
                    cancel_history(&mut state.current);
                    state.sequence += 1;
                    let session = Arc::new(HistorySession::start(
                        self.git.as_ref(),
                        &self.root,
                        format!("{}:history:{}", self.id, state.sequence),
                        oid,
                        ref_id.is_none(),
                        filters,
                    )?);
                    state.current = Some(Arc::clone(&session));
                    session
                }
            }
        };

        let result = session.next_page(&self.id);

        let mut state = self.history.lock().expect("history state lock poisoned");
        self.ensure_open()?;
        current_history(&state, &session.id)?;
        if result.is_err() {
            cancel_history(&mut state.current);
        }
        result
    }

    pub fn read_history_refs(&self) -> Result<HistoryRefs, CommandError> {
        self.ensure_open()?;
        let refs = read_refs(self.git.as_ref(), &self.root)?;
        self.ensure_open()?;
        Ok(HistoryRefs {
            worktree_id: self.id.clone(),
            refs,
        })
    }

    pub fn head_message(&self) -> Result<String, CommandError> {
        let oid = self.resolve_commit("HEAD")?;
        read_commit_message(self.git.as_ref(), &self.root, &oid)
    }

    pub fn read_commit_details(
        &self,
        history_id: &str,
        oid: &str,
    ) -> Result<CommitDetails, CommandError> {
        let commit = self.history_session(history_id)?.selected_commit(
            self.git.as_ref(),
            &self.root,
            oid,
        )?;
        let base_oid = commit.parent_oids.first().cloned();
        let message = read_commit_message(self.git.as_ref(), &self.root, oid)?;
        let files = read_commit_files(self.git.as_ref(), &self.root, oid, base_oid.as_deref())?
            .into_iter()
            .map(|entry| entry.view)
            .collect();
        self.history_session(history_id)?;
        Ok(CommitDetails {
            worktree_id: self.id.clone(),
            history_id: history_id.to_owned(),
            oid: oid.to_owned(),
            parent_oids: commit.parent_oids,
            base_oid,
            author_name: commit.author_name,
            committed_at: commit.committed_at,
            message,
            files,
        })
    }

    pub fn read_commit_diff(
        &self,
        history_id: &str,
        oid: &str,
        file_id: &str,
    ) -> Result<CommitDiff, CommandError> {
        let commit = self.history_session(history_id)?.selected_commit(
            self.git.as_ref(),
            &self.root,
            oid,
        )?;
        let base_oid = commit.parent_oids.first().map(String::as_str);
        let file = read_commit_files(self.git.as_ref(), &self.root, oid, base_oid)?
            .into_iter()
            .find(|entry| entry.view.file_id == file_id)
            .ok_or_else(|| {
                CommandError::new("stale_selection", "提交文件选择已失效，请重新选择。")
            })?;
        let text = read_commit_patch(self.git.as_ref(), &self.root, oid, base_oid, &file)?;
        let documents = read_commit_documents(
            self.git.as_ref(),
            &self.root,
            file.before.as_ref(),
            file.after.as_ref(),
            text.as_bytes(),
        )?;
        self.history_session(history_id)?;
        Ok(CommitDiff {
            worktree_id: self.id.clone(),
            history_id: history_id.to_owned(),
            oid: oid.to_owned(),
            file_id: file_id.to_owned(),
            text,
            documents,
        })
    }

    pub fn claim_history_timing(&self, history_id: &str) -> Result<bool, CommandError> {
        let state = self.history.lock().expect("history state lock poisoned");
        self.ensure_open()?;
        Ok(current_history(&state, history_id)?.claim_timing())
    }

    pub fn read_status(&self) -> Result<WorktreeSnapshot, CommandError> {
        let _operation = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        Ok(self.read_state()?.snapshot(&self.id))
    }

    pub fn read_diff(&self, file_id: &str) -> Result<FileDiff, CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        let file = state.file(file_id).ok_or_else(|| {
            CommandError::new("stale_selection", "文件状态已变化，请刷新后重试。")
        })?;
        self.file_diff(&mut diff, file, None)
    }

    pub fn stage_hunk(
        &self,
        diff_id: &str,
        hunk_index: usize,
    ) -> Result<StageHunkResult, CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let selection = diff
            .active
            .as_ref()
            .filter(|selection| selection.id == diff_id)
            .ok_or_else(|| {
                CommandError::new("stale_selection", "区块选择已失效，请重新打开文件 diff。")
            })?;
        let patch = selection.patch_for(hunk_index)?;
        let file_id = selection.file_id.clone();
        let path = selection.path.clone();

        let state = self.read_state()?;
        let current = find_current_file(&state, &file_id, &path);
        let unstaged = current
            .map(|file| read_patch(self.git.as_ref(), &self.root, file, false))
            .transpose()?;
        let valid = current.is_some_and(|file| file.can_stage && file.view.id == file_id)
            && unstaged.as_deref() == Some(selection.raw_patch.as_slice());
        if !valid {
            let refreshed = self.refresh_diff(&mut diff, current, unstaged)?;
            return Ok(StageHunkResult {
                outcome: StageHunkOutcome::StaleDiff,
                snapshot: state.snapshot(&self.id),
                diff: refreshed,
                error: None,
            });
        }

        self.ensure_open()?;
        let attempt = match apply_patch(self.git.as_ref(), &self.root, &patch, true) {
            Ok(()) => {
                self.ensure_open()?;
                apply_patch(self.git.as_ref(), &self.root, &patch, false)
            }
            Err(error) => Err(error),
        };

        diff.active = None;
        let state = self.read_state().map_err(refresh_hint)?;
        let current = find_current_file(&state, &file_id, &path);
        let refreshed = self
            .refresh_diff(&mut diff, current, None)
            .map_err(refresh_hint)?;
        Ok(StageHunkResult {
            outcome: if attempt.is_ok() {
                StageHunkOutcome::Staged
            } else {
                StageHunkOutcome::Failed
            },
            snapshot: state.snapshot(&self.id),
            diff: refreshed,
            error: attempt.err(),
        })
    }

    pub fn rebase_action(&self, action: RebaseAction) -> Result<RebaseActionResult, CommandError> {
        let mut diff = self.diff.lock().expect("worktree operation lock poisoned");
        self.ensure_open()?;
        let state = self.read_state()?;
        let (argument, editor) = match (&state.rebase, action) {
            (RebaseState::CanContinue, RebaseAction::Continue) => {
                ("--continue", Some(OsStr::new("/usr/bin/true")))
            }
            (RebaseState::CanContinue | RebaseState::Conflicted { .. }, RebaseAction::Abort) => {
                ("--abort", None)
            }
            _ => {
                return Err(CommandError::new(
                    "action_unavailable",
                    "当前 rebase 状态不支持此操作。",
                ));
            }
        };
        self.ensure_open()?;
        self.check_recovery_paths(
            OperationKind::Rebase,
            match action {
                RebaseAction::Abort => OperationStep::Abort,
                RebaseAction::Continue => OperationStep::Continue,
            },
        )?;
        let args = ["rebase", argument].map(OsStr::new);
        let result = self.git.run(GitRequest {
            root: Some(&self.root),
            args: &args,
            input: None,
            editor,
        });
        diff.active = None;
        let state = self.read_state().map_err(refresh_hint)?;
        let (outcome, error) = match result {
            Ok(output) if output.status.success() => (RebaseActionOutcome::Completed, None),
            Ok(_)
                if matches!(action, RebaseAction::Continue)
                    && matches!(state.rebase, RebaseState::Conflicted { .. }) =>
            {
                (RebaseActionOutcome::Conflicted, None)
            }
            Ok(output) => (
                RebaseActionOutcome::Failed,
                Some(CommandError::from_git(
                    "git_failed",
                    "Git 执行 rebase 操作失败。",
                    &output,
                )),
            ),
            Err(error) => (RebaseActionOutcome::Failed, Some(error)),
        };
        Ok(RebaseActionResult {
            outcome,
            snapshot: state.snapshot(&self.id),
            error,
        })
    }

    fn ensure_open(&self) -> Result<(), CommandError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(CommandError::new(
                "stale_worktree",
                "工作树会话已切换，请使用当前工作树。",
            ));
        }
        // After submodule deinit, Git would otherwise discover the parent
        // repository from the empty directory left behind.
        if !self
            .root
            .join(".git")
            .try_exists()
            .map_err(git::io_failed)?
        {
            return Err(CommandError::new(
                "stale_worktree",
                "工作树已移除或子模块已取消初始化，请重新打开仓库。",
            ));
        }
        Ok(())
    }

    fn history_session(&self, history_id: &str) -> Result<Arc<HistorySession>, CommandError> {
        let state = self.history.lock().expect("history state lock poisoned");
        self.ensure_open()?;
        current_history(&state, history_id).cloned()
    }

    fn read_state(&self) -> Result<WorktreeState, CommandError> {
        let state = WorktreeState::read(self.git.as_ref(), &self.root)?;
        let mut history = self.history.lock().expect("history state lock poisoned");
        if history.current.as_ref().is_some_and(|session| {
            session.tracks_head && Some(session.head_oid.as_str()) != state.head.oid()
        }) {
            cancel_history(&mut history.current);
        }
        Ok(state)
    }

    fn file_diff(
        &self,
        diff: &mut DiffState,
        file: &FileEntry,
        unstaged: Option<Vec<u8>>,
    ) -> Result<FileDiff, CommandError> {
        let staged = read_patch(self.git.as_ref(), &self.root, file, true)?;
        let unstaged = match unstaged {
            Some(raw) => raw,
            None => read_patch(self.git.as_ref(), &self.root, file, false)?,
        };
        let (staged_documents, unstaged_documents) =
            read_worktree_documents(self.git.as_ref(), &self.root, file, &staged, &unstaged)?;
        Ok(diff.update(
            &self.id,
            file,
            staged,
            unstaged,
            staged_documents,
            unstaged_documents,
        ))
    }

    fn refresh_diff(
        &self,
        diff: &mut DiffState,
        file: Option<&FileEntry>,
        unstaged: Option<Vec<u8>>,
    ) -> Result<Option<FileDiff>, CommandError> {
        if let Some(file) = file {
            self.file_diff(diff, file, unstaged).map(Some)
        } else {
            diff.active = None;
            Ok(None)
        }
    }
}

fn find_current_file<'a>(
    state: &'a WorktreeState,
    file_id: &str,
    path: &OsString,
) -> Option<&'a FileEntry> {
    state
        .file(file_id)
        .or_else(|| state.files.iter().find(|file| &file.path == path))
}

fn current_history<'a>(
    state: &'a HistoryState,
    id: &str,
) -> Result<&'a Arc<HistorySession>, CommandError> {
    state
        .current
        .as_ref()
        .filter(|session| session.id == id)
        .ok_or_else(|| CommandError::new("stale_history", "提交历史已刷新，请从首批重新读取。"))
}

fn cancel_history(history: &mut Option<Arc<HistorySession>>) {
    if let Some(session) = history.take() {
        session.cancel();
    }
}

fn refresh_hint(mut error: CommandError) -> CommandError {
    error.message = format!("请刷新工作树以核对 Git 操作结果。\n{}", error.message);
    error
}
