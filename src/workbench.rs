mod blame;
mod changes;
mod diff;
mod dock;
mod file_tree;
mod files;
mod history;
mod integration;
mod layout;
mod merge;
mod operations;
mod push;
pub(crate) mod rail;
mod rebase;
mod references;
mod roots;
mod search;
mod selection;
mod tabs;
mod terminal;
mod tools;
mod watch;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use bushlark_core::{
    CommandError, GitOperation, HistoryRef, RebaseState, RepositoryInfo, WorktreeSession,
    WorktreeSnapshot, WorktreeSummary,
};
use gpui_kit::component::{
    WindowExt,
    input::{InputEvent, InputState, TextareaState},
    notification::Notification,
};
use gpui_kit::*;

use crate::settings::{Settings, appearance_prefs, language, save_settings};
use crate::ui::head_label;
use dock::TerminalTabs;
use files::Files;
use history::History;
pub(crate) use history::ProjectLog;
use rail::{Tool, ToolRail};
use selection::CommitSelection;
use tabs::{Detached, Document, LogTab};
use watch::watch_repository;

pub enum WorkbenchEvent {
    Open(PathBuf),
    Activate,
    SelectRoot(PathBuf),
    ModulesChanged,
    CatalogChanged,
    HistoryChanged,
    Updated,
    HeadChanged,
}

impl EventEmitter<WorkbenchEvent> for Workbench {}

struct RepositoryData {
    status: WorktreeSnapshot,
    references: Vec<HistoryRef>,
    info: RepositoryInfo,
    operation: Option<GitOperation>,
}

impl RepositoryData {
    fn suggested_message(&self) -> &str {
        self.operation
            .as_ref()
            .and_then(|op| op.message.as_deref())
            .unwrap_or("")
    }

    fn load(session: &WorktreeSession) -> Result<Self, CommandError> {
        Ok(Self {
            status: session.read_status()?,
            references: session.read_history_refs()?.refs,
            info: session.read_repository_info()?,
            operation: session.read_operation()?,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Changes,
    Stashes,
    Worktrees,
    Submodules,
    Shelves,
    Remotes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CompactPane {
    Tools,
    Branches,
    Details,
}

pub struct Workbench {
    pub session: Arc<WorktreeSession>,
    pub common_dir: PathBuf,
    pub project_root: PathBuf,
    pub writes: Arc<Mutex<()>>,
    pub name: String,
    pub branch: String,
    pub active: bool,
    pub focus: FocusHandle,
    data: RepositoryData,
    panel: Panel,
    rail: ToolRail,
    terminals: TerminalTabs,
    notifications_open: bool,
    activity_from: usize,
    console_scroll: ScrollHandle,
    wrap_console: bool,
    branches_open: Option<bool>,
    inspector: bool,
    compact_pane: CompactPane,
    refreshing: bool,
    refresh_pending: bool,
    _watch: Task<()>,
    busy: Option<String>,
    saving_editor: Option<EntityId>,
    epoch: u64,
    snapshot_id: u64,
    console: Vec<String>,
    message: Entity<TextareaState>,
    file_filter: Entity<InputState>,
    checked: Entity<CommitSelection>,
    shelves: Vec<bushlark_core::ShelfEntry>,
    pub modules: Vec<bushlark_core::SubmoduleInfo>,
    nested: Vec<PathBuf>,
    shallow: bool,
    deleted_tag: Option<HistoryRef>,
    file_rewrite: Option<bushlark_core::FileRewrite>,
    selected_file: Option<String>,
    selected_staged: bool,
    show_filter: bool,
    change_tree: changes::ChangeTreeState,
    changes_focus: FocusHandle,
    changes_scroll: UniformListScrollHandle,
    file_focus: FocusHandle,
    branch_folders: references::BranchFolders,
    filtered_folders: Option<references::BranchFolders>,
    branch_filter: Entity<InputState>,
    files: Entity<Files>,
    log: History,
    pub project_log: bool,
    log_tabs: Vec<LogTab>,
    active_log: usize,
    tabs: Vec<Document>,
    active_tab: Option<usize>,
    detached: Option<Entity<Detached>>,
    amend: bool,
    signoff: bool,
    checks: bushlark_core::CommitChecks,
    author: Option<String>,
}

impl Workbench {
    pub fn new(
        session: WorktreeSession,
        summary: WorktreeSummary,
        common_dir: PathBuf,
        writes: Arc<Mutex<()>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = session
            .root()
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let branch = head_label(&summary.head);
        let rail = ToolRail::new(
            cx.global::<Settings>().repositories[session.root()]
                .project
                .rail
                .clone(),
        );
        let status = WorktreeSnapshot {
            worktree_id: summary.worktree_id,
            head: summary.head,
            files: vec![],
            rebase: RebaseState::Idle,
        };
        let tr = language(cx);
        let message = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(5)
                .placeholder(tr("Commit Message", "提交说明"))
        });
        let file_filter = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&file_filter, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter_changed(cx);
            }
        })
        .detach();
        let branch_filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Branch or tag", "分支或标签")));
        cx.subscribe(&branch_filter, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.filtered_folders = (!input.read(cx).value().is_empty())
                    .then(|| references::BranchFolders::all(true));
                cx.notify();
            }
        })
        .detach();
        let log = History::new(window, cx);
        let files = cx.new(|cx| Files::new(session.root(), window, cx));
        cx.subscribe_in(&files, window, Self::file_event).detach();
        let root = session.root().to_owned();
        let git_dir = common_dir.clone();
        let watch = cx.spawn_in(window, async move |owner, cx| {
            let watch = cx
                .background_executor()
                .spawn(async move { watch_repository(root, git_dir) })
                .await;
            let (_watcher, events) = match watch {
                Ok(watch) => watch,
                Err(error) => {
                    let _ = owner.update_in(cx, |this, w, cx| {
                        this.report(CommandError::new("watch", error.to_string()), w, cx)
                    });
                    return;
                }
            };
            while let Ok(event) = events.recv().await {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(260))
                    .await;
                if owner
                    .update_in(cx, |this, window, cx| {
                        if let Err(error) = event {
                            this.report(CommandError::new("watch", error.to_string()), window, cx);
                        }
                        if this.busy.is_some() || this.refreshing {
                            this.refresh_pending = true;
                        } else {
                            this.refresh(false, window, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let checked = cx.new(|_| CommitSelection::default());
        cx.observe(&checked, |_, _, cx| cx.notify()).detach();
        let mut locale = appearance_prefs(cx).locale;
        cx.observe_global_in::<Settings>(window, move |this, w, cx| {
            if locale == appearance_prefs(cx).locale {
                return;
            }
            locale = appearance_prefs(cx).locale;
            let tr = language(cx);
            this.log.search.update(cx, |field, cx| {
                field.set_placeholder(tr("Text or hash", "文本或哈希"), w, cx)
            });
            this.message.update(cx, |field, cx| {
                field.set_placeholder(tr("Commit Message", "提交说明"), w, cx)
            });
            this.branch_filter.update(cx, |field, cx| {
                field.set_placeholder(tr("Branch or tag", "分支或标签"), w, cx)
            });
            cx.notify();
        })
        .detach();
        cx.subscribe_in(
            &log.search,
            window,
            |this, input, event: &InputEvent, w, cx| match event {
                InputEvent::PressEnter { .. } => this.search_log(w, cx),
                InputEvent::Change if input.read(cx).value().is_empty() => this.search_log(w, cx),
                _ => {}
            },
        )
        .detach();
        cx.on_release(|this, cx| {
            if let Some(handle) = this.detached.take().and_then(|host| host.read(cx).handle) {
                let _ = handle.update(cx, |_, w, _| w.remove_window());
            }
            let session = this.session.clone();
            cx.background_executor()
                .spawn(async move { session.close() })
                .detach();
        })
        .detach();
        Self {
            project_root: session.root().to_path_buf(),
            session: Arc::new(session),
            common_dir,
            writes,
            name,
            branch,
            active: false,
            focus: cx.focus_handle(),
            data: RepositoryData {
                status,
                references: vec![],
                info: RepositoryInfo::default(),
                operation: None,
            },
            panel: Panel::Changes,
            rail,
            terminals: TerminalTabs::default(),
            notifications_open: false,
            activity_from: 1,
            console_scroll: ScrollHandle::new(),
            wrap_console: true,
            branches_open: None,
            inspector: true,
            compact_pane: CompactPane::Tools,
            refreshing: false,
            refresh_pending: false,
            _watch: watch,
            busy: None,
            saving_editor: None,
            epoch: 0,
            snapshot_id: 0,
            console: vec![format!("{}   {}", summary.git_version, summary.root_path)],
            message,
            file_filter,
            checked,
            deleted_tag: None,
            file_rewrite: None,
            selected_file: None,
            shelves: vec![],
            modules: vec![],
            nested: vec![],
            shallow: false,
            selected_staged: false,
            show_filter: false,
            change_tree: changes::ChangeTreeState::default(),
            changes_focus: cx.focus_handle(),
            changes_scroll: UniformListScrollHandle::new(),
            file_focus: cx.focus_handle(),
            branch_folders: references::BranchFolders::default(),
            filtered_folders: None,
            branch_filter,
            files,
            log,
            project_log: true,
            log_tabs: vec![LogTab::default()],
            active_log: 0,
            tabs: vec![],
            active_tab: None,
            detached: None,
            amend: false,
            signoff: false,
            checks: Default::default(),
            author: None,
        }
    }

    pub fn has_edits(&self, cx: &App) -> bool {
        let draft = self.message.read(cx).value();
        (!draft.trim().is_empty() && draft.as_str() != self.data.suggested_message())
            || self.tabs.iter().any(|tab| tab.needs_confirmation(cx))
    }

    pub fn focus_root(&mut self, previous: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let previous = previous.read(cx);
        self.branch_folders.clone_from(&previous.branch_folders);
        self.branches_open = previous.branches_open;
        if self.active_tab.is_none() {
            self.log.focus.focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
    }

    pub fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    pub fn can_close(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.busy.is_some() {
            let tr = language(cx);
            window.push_notification(
                Notification::warning(tr(
                    "Wait for the Git operation to finish.",
                    "请等待 Git 操作完成。",
                )),
                cx,
            );
            return false;
        }
        true
    }

    fn report(&mut self, error: CommandError, window: &mut Window, cx: &mut Context<Self>) {
        self.console.push(format!(
            "{}   {}",
            chrono::Local::now().format("%H:%M:%S"),
            error
        ));
        let message = if self.active {
            error.message
        } else {
            format!("{}\n{}", self.session.root().display(), error.message)
        };
        window.push_notification(Notification::error(message), cx);
        cx.notify();
    }

    pub fn save_project(&self, window: &mut Window, cx: &mut Context<Self>) {
        // Keep the user's copy authoritative until the checked write succeeds,
        // including when the window closes while Git is checking the index.
        let state = cx
            .global_mut::<Settings>()
            .repositories
            .get_mut(self.session.root())
            .unwrap();
        state.project_pending = true;
        let local = state.project.local;
        save_settings(window, cx);
        if !local {
            return;
        }
        self.query(
            window,
            cx,
            WorktreeSession::check_project_settings,
            |this, (), window, cx| {
                let root = this.session.root();
                let state = cx
                    .global_mut::<Settings>()
                    .repositories
                    .get_mut(root)
                    .unwrap();
                if let Err(error) = state.project.write(root) {
                    let message =
                        language(cx)("Could not save project settings.", "无法保存项目设置。");
                    window.push_notification(Notification::error(format!("{message} {error}")), cx);
                    return;
                }
                state.project_pending = false;
                save_settings(window, cx);
            },
        );
    }

    fn query<T: Send + 'static>(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&WorktreeSession) -> Result<T, CommandError> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let session = self.session.clone();
        let epoch = self.epoch;
        let task = cx
            .background_executor()
            .spawn(async move { work(&session) });
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |this, window, cx| {
                if epoch != this.epoch {
                    return;
                }
                match result {
                    Ok(value) => {
                        done(this, value, window, cx);
                        cx.notify();
                    }
                    Err(e) => this.report(e, window, cx),
                }
            });
        })
        .detach();
    }

    fn write(
        &mut self,
        label: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&WorktreeSession) -> Result<(), CommandError> + Send + 'static,
    ) {
        self.write_then(label, window, cx, work, |_, _, _, _| {});
    }

    fn write_then<T: Send + 'static>(
        &mut self,
        label: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&WorktreeSession) -> Result<T, CommandError> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.busy.is_some() {
            return;
        }
        let label = label.into();
        self.busy = Some(label.clone());
        self.console.push(format!(
            "{}   {label}",
            chrono::Local::now().format("%H:%M:%S")
        ));
        self.epoch += 1;
        self.refreshing = false;
        cx.notify();
        let session = self.session.clone();
        let writes = self.writes.clone();
        let task = cx.background_executor().spawn(async move {
            let _write = writes
                .lock()
                .expect("shared repository write lock poisoned");
            let result = work(&session);
            (result, RepositoryData::load(&session))
        });
        cx.spawn_in(window, async move |owner, cx| {
            let (outcome, fresh) = task.await;
            let _ = owner.update_in(cx, |this, window, cx| {
                this.busy = None;
                this.saving_editor = None;
                this.epoch += 1;
                match fresh {
                    Ok(data) => this.accept(data, true, window, cx),
                    Err(e) => {
                        this.report(e, window, cx);
                        this.refresh(true, window, cx);
                    }
                }
                match outcome {
                    Ok(value) => {
                        this.console.push(format!(
                            "{}   ✓ {label}",
                            chrono::Local::now().format("%H:%M:%S")
                        ));
                        done(this, value, window, cx);
                    }
                    Err(e) => this.report(e, window, cx),
                }
                cx.emit(WorkbenchEvent::Updated);
                if std::mem::take(&mut this.refresh_pending) {
                    this.refresh(false, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn refresh(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() || self.refreshing {
            return;
        }
        self.refreshing = true;
        let epoch = self.epoch;
        let session = self.session.clone();
        let task = cx
            .background_executor()
            .spawn(async move { RepositoryData::load(&session) });
        cx.spawn_in(window, async move |owner, cx| {
            let outcome = task.await;
            let _ = owner.update_in(cx, |this, window, cx| {
                if this.epoch != epoch {
                    return;
                }
                this.refreshing = false;
                match outcome {
                    Ok(data) => this.accept(data, force, window, cx),
                    Err(e) => this.report(e, window, cx),
                }
                if std::mem::take(&mut this.refresh_pending) {
                    this.refresh(false, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn accept(
        &mut self,
        data: RepositoryData,
        force: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_stale_change_drag(&data.status, window, cx);
        let head_changed = self.data.status.head != data.status.head;
        if self.data.suggested_message() != data.suggested_message()
            && self.message.read(cx).value().as_str() == self.data.suggested_message()
        {
            self.message.update(cx, |field, cx| {
                field.set_value(data.suggested_message().to_owned(), window, cx);
            });
        }
        let refs_changed = self.data.references != data.references;
        let reload = force || head_changed || refs_changed || self.log.page.is_none();
        self.branch = head_label(&data.status.head);
        if head_changed {
            self.amend = false;
            self.log.selected = None;
            cx.emit(WorkbenchEvent::HeadChanged);
        }
        if let Some(scope) = self.log.scope.as_ref()
            && !scope.starts_with("revision:")
            && !data.references.iter().any(|r| &r.id == scope)
        {
            self.log.scope = None;
        }
        self.log.badges.clear();
        for reference in &data.references {
            self.log
                .badges
                .entry(reference.oid.clone())
                .or_default()
                .push(reference.name.clone());
        }
        let root = self.session.root();
        let settings = cx
            .global_mut::<Settings>()
            .repositories
            .get_mut(root)
            .unwrap();
        if settings.reconcile_lists(&data.status.files) {
            save_settings(window, cx);
        }
        self.checked.update(cx, |selection, cx| {
            selection.update_files(&data.status.files, data.operation.is_some());
            cx.notify();
        });
        if data.operation.as_ref().is_some_and(|op| op.conflicted) {
            self.rail.show(Tool::Commit);
            self.panel = Panel::Changes;
            self.compact_pane = CompactPane::Tools;
        }
        self.data = data;
        self.snapshot_id += 1;
        if reload {
            self.load_log(false, window, cx);
        }
        self.query(
            window,
            cx,
            WorktreeSession::submodules,
            move |this, modules, _, cx| {
                let changed = this.modules != modules;
                if changed {
                    this.modules = modules;
                    this.files
                        .update(cx, |files, cx| files.set_modules(&this.modules, cx));
                }
                if changed || force {
                    cx.emit(WorkbenchEvent::ModulesChanged);
                }
            },
        );
        if refs_changed || head_changed {
            cx.emit(WorkbenchEvent::CatalogChanged);
        }
        self.update_panel(window, cx);
        self.read_files(window, cx);
        self.refresh_comparisons(window, cx);
    }
}
