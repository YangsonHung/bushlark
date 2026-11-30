use crate::diagnostics::Operation;
use bushlark_core::{
    CommandError, CommitDetails, CommitDiff, FileDiff, GitRunner, HistoryFilters, HistoryPage,
    HistoryRefs, RebaseAction, RebaseActionResult, StageHunkResult, SystemGit, WorktreeSession,
    WorktreeSnapshot, WorktreeSummary, clone_repository, initialize_repository,
};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::State;

type Reply<T> = Result<T, CommandError>;

#[derive(Clone)]
pub struct Desktop(Arc<DesktopState>);

struct DesktopState {
    git: Arc<dyn GitRunner>,
    next_worktree: AtomicU64,
    current: Mutex<Option<Arc<WorktreeSession>>>,
    writes: Mutex<()>,
}

enum WorktreeLaunch {
    Open,
    Initialize,
    Clone(String),
}

impl WorktreeLaunch {
    fn action(&self) -> &'static str {
        match self {
            Self::Open => "open_worktree",
            Self::Initialize => "init_worktree",
            Self::Clone(_) => "clone_worktree",
        }
    }
}

impl Default for Desktop {
    fn default() -> Self {
        Self(Arc::new(DesktopState {
            git: Arc::new(SystemGit),
            next_worktree: AtomicU64::new(1),
            current: Mutex::new(None),
            writes: Mutex::new(()),
        }))
    }
}

impl Desktop {
    fn open(&self, path: &Path, launch: WorktreeLaunch) -> Reply<WorktreeSummary> {
        let _write = self.0.writes.lock().map_err(session_lock_error)?;
        match launch {
            WorktreeLaunch::Open => {}
            WorktreeLaunch::Initialize => initialize_repository(self.0.git.as_ref(), path)?,
            WorktreeLaunch::Clone(url) => clone_repository(self.0.git.as_ref(), &url, path)?,
        }
        let next = self.0.next_worktree.fetch_add(1, Ordering::Relaxed);
        let (session, summary) =
            WorktreeSession::open(format!("worktree-{next}"), path, self.0.git.clone())?;
        let previous = self
            .0
            .current
            .lock()
            .map_err(session_lock_error)?
            .replace(Arc::new(session));
        if let Some(previous) = previous {
            previous.close();
        }
        Ok(summary)
    }

    fn worktree(&self, id: &str) -> Reply<Arc<WorktreeSession>> {
        self.0
            .current
            .lock()
            .map_err(session_lock_error)?
            .as_ref()
            .filter(|session| session.id() == id)
            .cloned()
            .ok_or_else(stale_worktree)
    }

    fn write<T>(&self, id: &str, work: impl FnOnce(&WorktreeSession) -> Reply<T>) -> Reply<T> {
        let _write = self.0.writes.lock().map_err(session_lock_error)?;
        let session = self.worktree(id)?;
        work(&session)
    }

    fn close_worktree(&self, id: &str) -> Reply<()> {
        let _write = self.0.writes.lock().map_err(session_lock_error)?;
        let session = self
            .0
            .current
            .lock()
            .map_err(session_lock_error)?
            .take_if(|session| session.id() == id)
            .ok_or_else(stale_worktree)?;
        session.close();
        Ok(())
    }

    pub fn close(&self) {
        let session = self.0.current.lock().ok().and_then(|mut slot| slot.take());
        if let Some(session) = session {
            session.close();
        }
    }
}

fn session_lock_error<T>(_: std::sync::PoisonError<T>) -> CommandError {
    CommandError::new("git_failed", "无法读取工作树会话")
}

fn stale_worktree() -> CommandError {
    CommandError::new("stale_worktree", "当前工作树已切换")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRequest {
    path: String,
    trace_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneRequest {
    #[serde(flatten)]
    destination: OpenRequest,
    url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeRequest {
    worktree_id: String,
    trace_id: String,
}

impl WorktreeRequest {
    fn operation(&self, action: &'static str) -> Operation {
        Operation::new(
            action,
            self.trace_id.clone(),
            Some(self.worktree_id.clone()),
        )
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRequest {
    #[serde(flatten)]
    worktree: WorktreeRequest,
    history_id: Option<String>,
    ref_id: Option<String>,
    filters: Option<HistoryFilters>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitRequest {
    #[serde(flatten)]
    worktree: WorktreeRequest,
    history_id: String,
    oid: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDiffRequest {
    #[serde(flatten)]
    commit: CommitRequest,
    file_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRequest {
    #[serde(flatten)]
    worktree: WorktreeRequest,
    file_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageRequest {
    #[serde(flatten)]
    worktree: WorktreeRequest,
    diff_id: String,
    hunk_index: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebaseRequest {
    #[serde(flatten)]
    worktree: WorktreeRequest,
    action: RebaseAction,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimingRequest {
    #[serde(flatten)]
    worktree: WorktreeRequest,
    history_id: String,
    first_screen_ms: f64,
    batch_to_paint_ms: f64,
}

async fn execute<T: Send + 'static>(
    mut operation: Operation,
    work: impl FnOnce(&mut Operation) -> Reply<T> + Send + 'static,
) -> Reply<T> {
    operation.validate()?;
    tauri::async_runtime::spawn_blocking(move || {
        let result = work(&mut operation);
        if let Err(error) = &result {
            operation.report("operation_failed", "failed", json!({}), Some(error));
        }
        result
    })
    .await
    .map_err(|_| CommandError::new("git_failed", "后台 Git 操作未完成"))?
}

#[tauri::command]
pub async fn open_worktree(
    request: OpenRequest,
    desktop: State<'_, Desktop>,
) -> Reply<WorktreeSummary> {
    launch_worktree(request, WorktreeLaunch::Open, desktop.inner().clone()).await
}

#[tauri::command]
pub async fn init_worktree(
    request: OpenRequest,
    desktop: State<'_, Desktop>,
) -> Reply<WorktreeSummary> {
    launch_worktree(request, WorktreeLaunch::Initialize, desktop.inner().clone()).await
}

#[tauri::command]
pub async fn clone_worktree(
    request: CloneRequest,
    desktop: State<'_, Desktop>,
) -> Reply<WorktreeSummary> {
    launch_worktree(
        request.destination,
        WorktreeLaunch::Clone(request.url),
        desktop.inner().clone(),
    )
    .await
}

async fn launch_worktree(
    request: OpenRequest,
    launch: WorktreeLaunch,
    desktop: Desktop,
) -> Reply<WorktreeSummary> {
    execute(
        Operation::new(launch.action(), request.trace_id, None),
        move |operation| {
            let summary = desktop.open(Path::new(&request.path), launch)?;
            operation.resource_id = Some(summary.worktree_id.clone());
            operation.report("worktree_opened", "success", json!({}), None);
            Ok(summary)
        },
    )
    .await
}

#[tauri::command]
pub async fn close_worktree(request: WorktreeRequest, desktop: State<'_, Desktop>) -> Reply<()> {
    let desktop = desktop.inner().clone();
    execute(request.operation("close_worktree"), move |_| {
        desktop.close_worktree(&request.worktree_id)
    })
    .await
}

#[tauri::command]
pub async fn read_history_page(
    request: HistoryRequest,
    desktop: State<'_, Desktop>,
) -> Reply<HistoryPage> {
    let desktop = desktop.inner().clone();
    execute(
        request.worktree.operation("read_history_page"),
        move |operation| {
            let session = desktop.worktree(&request.worktree.worktree_id)?;
            let page = session.read_history_page_with_filters(
                request.history_id.as_deref(),
                request.ref_id.as_deref(),
                request.filters.as_ref(),
            )?;
            if request.history_id.is_none() && request.ref_id.is_none() && request.filters.is_none()
            {
                operation.report(
                    "history_first_batch",
                    "success",
                    json!({ "git_read_ms": page.git_read_ms, "layout_ms": page.layout_ms }),
                    None,
                );
            }
            Ok(page)
        },
    )
    .await
}

#[tauri::command]
pub async fn read_history_refs(
    request: WorktreeRequest,
    desktop: State<'_, Desktop>,
) -> Reply<HistoryRefs> {
    let desktop = desktop.inner().clone();
    execute(request.operation("read_history_refs"), move |_| {
        desktop.worktree(&request.worktree_id)?.read_history_refs()
    })
    .await
}

#[tauri::command]
pub async fn read_commit_details(
    request: CommitRequest,
    desktop: State<'_, Desktop>,
) -> Reply<CommitDetails> {
    let desktop = desktop.inner().clone();
    execute(
        request.worktree.operation("read_commit_details"),
        move |_| {
            desktop
                .worktree(&request.worktree.worktree_id)?
                .read_commit_details(&request.history_id, &request.oid)
        },
    )
    .await
}

#[tauri::command]
pub async fn read_commit_diff(
    request: CommitDiffRequest,
    desktop: State<'_, Desktop>,
) -> Reply<CommitDiff> {
    let desktop = desktop.inner().clone();
    execute(
        request.commit.worktree.operation("read_commit_diff"),
        move |_| {
            desktop
                .worktree(&request.commit.worktree.worktree_id)?
                .read_commit_diff(
                    &request.commit.history_id,
                    &request.commit.oid,
                    &request.file_id,
                )
        },
    )
    .await
}

#[tauri::command]
pub async fn read_status(
    request: WorktreeRequest,
    desktop: State<'_, Desktop>,
) -> Reply<WorktreeSnapshot> {
    let desktop = desktop.inner().clone();
    execute(request.operation("read_status"), move |_| {
        desktop.worktree(&request.worktree_id)?.read_status()
    })
    .await
}

#[tauri::command]
pub async fn read_diff(request: FileRequest, desktop: State<'_, Desktop>) -> Reply<FileDiff> {
    let desktop = desktop.inner().clone();
    execute(request.worktree.operation("read_diff"), move |_| {
        desktop
            .worktree(&request.worktree.worktree_id)?
            .read_diff(&request.file_id)
    })
    .await
}

#[tauri::command]
pub async fn stage_hunk(
    request: StageRequest,
    desktop: State<'_, Desktop>,
) -> Reply<StageHunkResult> {
    let desktop = desktop.inner().clone();
    execute(request.worktree.operation("stage_hunk"), move |operation| {
        let result = desktop.write(&request.worktree.worktree_id, |session| {
            session.stage_hunk(&request.diff_id, request.hunk_index)
        })?;
        operation.report(
            "hunk_staged",
            &result.outcome,
            json!({}),
            result.error.as_ref(),
        );
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn rebase_action(
    request: RebaseRequest,
    desktop: State<'_, Desktop>,
) -> Reply<RebaseActionResult> {
    let desktop = desktop.inner().clone();
    let action = match request.action {
        RebaseAction::Continue => "continue_rebase",
        RebaseAction::Abort => "abort_rebase",
    };
    execute(request.worktree.operation(action), move |operation| {
        let result = desktop.write(&request.worktree.worktree_id, |session| {
            session.rebase_action(request.action)
        })?;
        operation.report(
            "rebase_action_finished",
            &result.outcome,
            json!({}),
            result.error.as_ref(),
        );
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn record_history_timing(
    request: TimingRequest,
    desktop: State<'_, Desktop>,
) -> Reply<()> {
    let desktop = desktop.inner().clone();
    execute(
        request.worktree.operation("record_history_timing"),
        move |operation| {
            let durations = [request.first_screen_ms, request.batch_to_paint_ms];
            if !durations
                .iter()
                .all(|value| value.is_finite() && *value >= 0.0)
            {
                return Err(CommandError::new(
                    "invalid_request",
                    "首屏计时必须为有效的毫秒数",
                ));
            }
            let session = desktop.worktree(&request.worktree.worktree_id)?;
            if session.claim_history_timing(&request.history_id)? {
                operation.report(
                    "history_first_paint",
                    "success",
                    json!({
                        "first_screen_ms": request.first_screen_ms,
                        "batch_to_paint_ms": request.batch_to_paint_ms,
                    }),
                    None,
                );
            }
            Ok(())
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closes_only_the_matching_worktree() {
        struct TestDirectory(std::path::PathBuf);

        impl Drop for TestDirectory {
            fn drop(&mut self) {
                match std::process::Command::new("/usr/bin/trash")
                    .arg(&self.0)
                    .status()
                {
                    Ok(status) if status.success() => {}
                    failure => {
                        eprintln!("Could not trash fixture {} ({failure:?})", self.0.display())
                    }
                }
            }
        }

        let path =
            std::env::temp_dir().join(format!("bushlark-desktop-close-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let fixture = TestDirectory(path);
        let desktop = Desktop::default();
        let first = desktop
            .open(&fixture.0, WorktreeLaunch::Initialize)
            .unwrap();
        let second = desktop.open(&fixture.0, WorktreeLaunch::Open).unwrap();
        let session = desktop.worktree(&second.worktree_id).unwrap();

        assert_eq!(
            desktop.close_worktree(&first.worktree_id).unwrap_err().code,
            "stale_worktree"
        );
        assert!(Arc::ptr_eq(
            &desktop.worktree(&second.worktree_id).unwrap(),
            &session
        ));
        desktop.close_worktree(&second.worktree_id).unwrap();
        assert!(desktop.worktree(&second.worktree_id).is_err());
        assert_eq!(session.read_status().unwrap_err().code, "stale_worktree");
    }

    #[test]
    fn history_request_accepts_head_and_local_ref_starts() {
        let head: HistoryRequest = serde_json::from_value(json!({
            "worktreeId": "worktree-1",
            "traceId": "trace-1",
        }))
        .unwrap();
        assert!(head.history_id.is_none());
        assert!(head.ref_id.is_none());
        assert!(head.filters.is_none());

        let branch: HistoryRequest = serde_json::from_value(json!({
            "worktreeId": "worktree-1",
            "traceId": "trace-2",
            "refId": "refs/heads/topic",
            "filters": {"author": "Alice", "since": 1003, "until": 1205, "path": "notes[1].txt"},
        }))
        .unwrap();
        assert_eq!(branch.worktree.worktree_id, "worktree-1");
        assert_eq!(branch.ref_id.as_deref(), Some("refs/heads/topic"));
        let filters = branch.filters.unwrap();
        assert_eq!(filters.author.as_deref(), Some("Alice"));
        assert_eq!(filters.since, Some(1003));
        assert_eq!(filters.until, Some(1205));
        assert_eq!(filters.path.as_deref(), Some("notes[1].txt"));
    }

    #[test]
    fn historical_diff_request_binds_worktree_commit_and_file() {
        let request: CommitDiffRequest = serde_json::from_value(json!({
            "worktreeId": "worktree-1",
            "traceId": "trace-3",
            "historyId": "history-1",
            "oid": "commit-oid",
            "fileId": "file-1",
        }))
        .unwrap();

        assert_eq!(request.commit.worktree.worktree_id, "worktree-1");
        assert_eq!(request.commit.history_id, "history-1");
        assert_eq!(request.commit.oid, "commit-oid");
        assert_eq!(request.file_id, "file-1");
    }
}
