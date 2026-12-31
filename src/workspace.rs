mod launcher;
mod menu;
mod open_project;
mod roots;
mod switcher;
mod windows;

use open_project::Closing;
use windows::Project;
pub(crate) use windows::Projects;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use bushlark_core::{
    CloneOptions, CommandError, SystemGit, WorktreeSession, WorktreeSummary, clone_with_options,
    initialize_repository,
};
use gpui_kit::component::{
    TitleBar, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputEvent, InputState},
    notification::Notification,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::settings::{self, OpenProject, Recent, Settings, language, prefs, save_settings};
use crate::shortcuts::*;
use crate::ui::{
    form::Form,
    head_label, icon, key_label, label,
    theme::{Region, palette},
    title_button,
};
use crate::workbench::{Workbench, WorkbenchEvent};

enum Launch {
    Open,
    Initialize,
    Clone(String, CloneOptions),
}

struct Opened {
    session: WorktreeSession,
    summary: WorktreeSummary,
    common_dir: PathBuf,
    settings_check: Result<(), CommandError>,
    remember: Option<OpenProject>,
}

impl Opened {
    fn open(id: String, path: PathBuf, mode: Launch) -> Result<Self, CommandError> {
        match mode {
            Launch::Open => {}
            Launch::Initialize => initialize_repository(&SystemGit, &path)?,
            Launch::Clone(url, options) => clone_with_options(&SystemGit, &url, &path, options)?,
        }
        let (session, summary) = WorktreeSession::open(id, &path, Arc::new(SystemGit))?;
        let common_dir = session.common_dir()?;
        Ok(Self {
            settings_check: session.check_project_settings(),
            session,
            summary,
            common_dir,
            remember: None,
        })
    }
}

pub fn start(paths: Vec<PathBuf>, check: bool, cx: &mut App) {
    windows::init(cx);
    let options = windows::options(!paths.is_empty(), true, check, cx);
    let main = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| {
            let mut workspace = Workspace::new(!paths.is_empty(), window, cx);
            for path in paths {
                workspace.open(path, Launch::Open, window, cx);
            }
            workspace
        })
    });
    cx.spawn(async move |cx| match main.await {
        Ok(_) if check => {
            println!("Bushlark {} ready", env!("CARGO_PKG_VERSION"));
            cx.update(|cx| cx.quit());
        }
        Ok(_) => {}
        Err(error) => {
            eprintln!("Could not open Bushlark: {error:#}");
            std::process::exit(1);
        }
    })
    .detach();
}

struct Workspace {
    focus: FocusHandle,
    search: Entity<InputState>,
    recent_selection: Option<usize>,
    recent_scroll: ScrollHandle,
    workbench_sized: bool,
    launcher_bounds: Option<Bounds<Pixels>>,
    workbench_bounds: Option<Bounds<Pixels>>,
    switcher: switcher::Switcher,
    sequence: u64,
}

impl Workspace {
    fn new(workbench_sized: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        #[cfg(target_os = "macos")]
        crate::ui::macos::install_material(window, cx);
        window.set_window_title("Bushlark");
        if !workbench_sized {
            cx.global_mut::<Projects>().launcher = Some(window.window_handle());
        }
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let owner = cx.weak_entity();
        window.on_window_should_close(cx, move |w, cx| {
            owner
                .update(cx, |this, cx| this.request_close(Closing::Window, w, cx))
                .unwrap_or(true)
        });
        let mut locale = settings::appearance_prefs(cx).locale;
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(language(cx)("Search projects", "搜索项目"))
        });
        cx.observe_global_in::<Settings>(window, move |this, w, cx| {
            let current = settings::appearance_prefs(cx).locale;
            if locale != current {
                locale = current;
                this.search.update(cx, |input, cx| {
                    input.set_placeholder(language(cx)("Search projects", "搜索项目"), w, cx);
                });
            }
        })
        .detach();
        cx.subscribe_in(
            &search,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.recent_selection = None;
                    this.recent_scroll.scroll_to_item(0);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let path = PathBuf::from(this.search.read(cx).value().as_ref());
                    if path.is_absolute() {
                        this.open(path, Launch::Open, window, cx);
                    } else {
                        this.open_selected(window, cx);
                    }
                }
                _ => {}
            },
        )
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                Projects::select(window, cx);
                if let Some(view) = Projects::current(window, cx) {
                    view.update(cx, |repo, cx| repo.refresh(false, window, cx));
                }
            } else if this.switcher.open {
                this.switcher.open = false;
                cx.notify();
            }
        })
        .detach();
        cx.observe_global::<Projects>(|_, cx| cx.notify()).detach();
        if let Some(error) = cx.global::<Settings>().load_error.clone() {
            window.defer(cx, move |window, cx| {
                window.push_notification(Notification::error(error), cx);
            });
        }
        Self {
            focus,
            search,
            recent_selection: None,
            recent_scroll: ScrollHandle::new(),
            workbench_sized,
            launcher_bounds: None,
            workbench_bounds: None,
            switcher: switcher::Switcher::new(cx),
            sequence: 0,
        }
    }

    fn open(&mut self, path: PathBuf, mode: Launch, window: &mut Window, cx: &mut Context<Self>) {
        let destination = if Projects::current(window, cx).is_some() {
            prefs(cx).open_project
        } else {
            OpenProject::NewWindow
        };
        if destination != OpenProject::NewWindow && !Projects::can_close(window, false, cx) {
            return;
        }
        self.open_with(path, mode, destination, window, cx);
    }

    fn open_paths(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        if let [path] = paths {
            self.open(path.clone(), Launch::Open, window, cx);
        } else if Projects::can_close(window, false, cx) {
            for path in paths {
                self.open_with(
                    path.clone(),
                    Launch::Open,
                    OpenProject::NewWindow,
                    window,
                    cx,
                );
            }
        }
    }

    fn open_with(
        &mut self,
        path: PathBuf,
        mode: Launch,
        destination: OpenProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sequence += 1;
        let ticket = self.sequence;
        let request = (window.window_handle(), ticket);
        cx.global_mut::<Projects>().pending.insert(request);
        let id = format!(
            "worktree-{}-{ticket}",
            window.window_handle().window_id().as_u64()
        );
        let task = cx
            .background_executor()
            .spawn(async move { Opened::open(id, path, mode) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                cx.global_mut::<Projects>().pending.remove(&request);
                match result {
                    Ok(opened) => {
                        this.add(opened, destination, ticket == this.sequence, window, cx)
                    }
                    Err(error) => {
                        if !cx.global::<Projects>().loading(window)
                            && Projects::current(window, cx).is_none()
                        {
                            this.show_launcher(window, cx);
                        }
                        window.push_notification(Notification::error(error.message), cx)
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn add(
        &mut self,
        opened: Opened,
        destination: OpenProject,
        activate: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = opened.session.root();
        let projects = cx.global::<Projects>();
        if let Some(existing) = projects.open.iter().find(|p| p.info.path == path) {
            if activate {
                Projects::focus(existing.window, cx);
            }
            return;
        }
        if projects.opening.contains(path) {
            return;
        }
        if Projects::current(window, cx).is_none() {
            let active = window.is_window_active() || crate::driver_mode();
            self.attach(opened, active, window, cx);
            return;
        }
        match destination {
            OpenProject::Ask => self.ask_open_project(opened, window, cx),
            OpenProject::NewWindow => windows::open_window(Some(opened), activate, window, cx),
            OpenProject::ThisWindow => {
                self.request_close(Closing::Replace(Box::new(opened)), window, cx);
            }
        }
    }

    fn make_workbench(
        &self,
        opened: Opened,
        project_root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Workbench> {
        let writes = cx
            .global::<Projects>()
            .open
            .iter()
            .flat_map(|p| &p.roots)
            .map(|view| view.read(cx))
            .find(|repo| repo.common_dir == opened.common_dir)
            .map(|repo| repo.writes.clone())
            .unwrap_or_else(|| Arc::new(Mutex::new(())));
        let view = cx.new(|cx| {
            let mut workbench = Workbench::new(
                opened.session,
                opened.summary,
                opened.common_dir,
                writes,
                window,
                cx,
            );
            workbench.project_root = project_root;
            workbench
        });
        cx.subscribe_in(
            &view,
            window,
            |this, origin, event, window, cx| match event {
                WorkbenchEvent::Open(path) => this.open(path.clone(), Launch::Open, window, cx),
                WorkbenchEvent::Activate => {
                    this.activate_root(origin.clone(), window, cx);
                    Projects::activate(window, cx);
                }
                WorkbenchEvent::SelectRoot(path) => this.select_root(path, window, cx),
                WorkbenchEvent::ModulesChanged => this.sync_modules(origin.clone(), window, cx),
                WorkbenchEvent::HistoryChanged => {
                    this.rebuild_log(window, cx);
                }
                WorkbenchEvent::CatalogChanged => {
                    if let Some(active) = Projects::current(window, cx)
                        && &active != origin
                    {
                        active.update(cx, |_, cx| cx.notify());
                    }
                    cx.notify();
                }
                WorkbenchEvent::Updated | WorkbenchEvent::HeadChanged => {
                    let repo = origin.read(cx);
                    let root = repo.session.root().to_owned();
                    let common = repo.common_dir.clone();
                    let head = repo.branch.clone();
                    if matches!(event, WorkbenchEvent::HeadChanged)
                        && let Some(entry) = cx
                            .global_mut::<Projects>()
                            .open
                            .iter_mut()
                            .find(|p| p.info.path == root)
                    {
                        entry.info.branch.clone_from(&head);
                    }
                    if let Some(recent) = cx
                        .global_mut::<Settings>()
                        .recent
                        .iter_mut()
                        .find(|r| r.path == root)
                        && recent.branch != head
                    {
                        recent.branch = head;
                        save_settings(window, cx);
                        menus(cx);
                    }
                    if matches!(event, WorkbenchEvent::Updated) {
                        let others = cx.global::<Projects>().open.clone();
                        for other in others {
                            for view in &other.roots {
                                let repo = view.read(cx);
                                let parent = repo
                                    .modules
                                    .iter()
                                    .any(|m| repo.session.root().join(&m.path) == root);
                                if view != origin && (repo.common_dir == common || parent) {
                                    other.update(view, cx, |repo, window, cx| {
                                        repo.refresh(true, window, cx)
                                    });
                                }
                            }
                        }
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        view
    }

    fn attach(
        &mut self,
        opened: Opened,
        activate: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = opened.session.root();
        let info = Recent {
            path: path.to_owned(),
            branch: head_label(&opened.summary.head),
        };
        let settings = cx.global_mut::<Settings>();
        if let Some(policy) = opened.remember {
            settings.update_preferences(|prefs| prefs.open_project = policy);
        }
        settings.remember(&info.path, info.branch.clone());
        let state = settings.repositories.get_mut(&info.path).unwrap();
        if let Err(error) =
            state
                .project
                .open(&info.path, &opened.settings_check, state.project_pending)
        {
            let message = language(cx)("Could not load project settings.", "无法读取项目设置。");
            window.push_notification(Notification::warning(format!("{message} {error}")), cx);
        }
        save_settings(window, cx);
        let view = self.make_workbench(opened, info.path.clone(), window, cx);
        let handle = window.window_handle();
        let projects = cx.global_mut::<Projects>();
        if projects.launcher == Some(handle) {
            projects.launcher = None;
        }
        projects.open.push(Project {
            window: handle,
            roots: vec![view.clone()],
            timeline: Default::default(),
            hidden_roots: Default::default(),
            workbench: view.clone(),
            info,
        });
        menus(cx);
        self.resize_for_page(true, window, cx);
        if activate {
            Projects::select(window, cx);
        }
        view.update(cx, |repo, cx| {
            window.set_window_title(&format!("{} — Bushlark", repo.name));
            if cx.global::<Settings>().repositories[repo.session.root()].project_pending {
                repo.save_project(window, cx);
            }
            repo.focus.focus(window, cx);
            repo.refresh(false, window, cx);
        });
        cx.notify();
    }

    fn resize_for_page(&mut self, workbench: bool, window: &mut Window, cx: &App) {
        if self.workbench_sized == workbench {
            return;
        }
        self.workbench_sized = workbench;
        window.set_traffic_light_position(windows::traffic_lights(workbench));
        if window.is_maximized() || window.is_fullscreen() {
            return;
        }
        let saved = if workbench {
            self.launcher_bounds = Some(window.bounds());
            self.workbench_bounds
        } else {
            self.workbench_bounds = Some(window.bounds());
            self.launcher_bounds
        };
        windows::restore_page(window, cx, workbench, saved);
    }

    fn launcher(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(existing) = cx.global::<Projects>().launcher {
            Projects::focus(existing, cx);
        } else {
            windows::open_window(None, true, window, cx);
        }
    }

    fn show_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.global_mut::<Projects>().launcher = Some(window.window_handle());
        self.resize_for_page(false, window, cx);
        self.recent_selection = None;
        self.recent_scroll.scroll_to_item(0);
        window.set_window_title("Bushlark");
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn quit(window: &mut Window, cx: &mut App) {
        let can_quit = |window: &mut Window, cx: &mut App| {
            Projects::can_close(window, true, cx)
                && cx
                    .global::<Projects>()
                    .open
                    .clone()
                    .iter()
                    .flat_map(|p| &p.roots)
                    .all(|view| view.update(cx, |repo, cx| repo.can_close(window, cx)))
        };
        if !can_quit(window, cx) {
            return;
        }
        let mut roots = cx.global::<Projects>().open.iter().flat_map(|p| &p.roots);
        let edits = roots.clone().any(|view| view.read(cx).has_edits(cx));
        let terminals = roots.any(|view| view.read(cx).has_terminals(cx));
        if !edits && !terminals {
            cx.quit();
            return;
        }
        let tr = language(cx);
        Form::new(
            if terminals {
                if edits {
                    tr(
                        "Discard edits, end terminal sessions and quit?",
                        "放弃编辑、结束终端会话并退出？",
                    )
                } else {
                    tr("End terminal sessions and quit?", "结束终端会话并退出？")
                }
            } else {
                tr(
                    "Discard unsaved edits and quit?",
                    "放弃未保存的编辑并退出？",
                )
            },
            tr("Quit", "退出"),
        )
        .danger()
        .open(window, cx, move |_, w, cx| {
            if can_quit(w, cx) {
                cx.quit();
            }
            true
        });
    }

    fn request_close(
        &mut self,
        action: Closing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !Projects::can_close(window, false, cx) {
            return false;
        }
        let Some(project) = Projects::for_window(window, cx).cloned() else {
            return true;
        };
        if !project
            .roots
            .iter()
            .all(|repo| repo.update(cx, |view, cx| view.can_close(window, cx)))
        {
            return false;
        }
        let edits = project.roots.iter().any(|view| view.read(cx).has_edits(cx));
        let terminals = project
            .roots
            .iter()
            .any(|view| view.read(cx).has_terminals(cx));
        if !edits && !terminals {
            if matches!(action, Closing::Window) {
                return true;
            }
            self.finish_close(action, window, cx);
            return false;
        }
        let tr = language(cx);
        let owner = cx.weak_entity();
        let action = std::cell::Cell::new(Some(action));
        Form::new(
            if terminals {
                if edits {
                    tr(
                        "Discard edits and end terminal sessions?",
                        "放弃编辑并结束终端会话？",
                    )
                } else {
                    tr("End terminal sessions?", "结束终端会话？")
                }
            } else {
                tr("Discard unsaved edits?", "放弃未保存的编辑？")
            },
            tr("Close Repository", "关闭仓库"),
        )
        .note(project.info.path.display().to_string())
        .danger()
        .open(window, cx, move |_, w, cx| {
            let _ = owner.update(cx, |this, cx| {
                if Projects::for_window(w, cx).is_some_and(|p| p.roots == project.roots)
                    && Projects::can_close(w, false, cx)
                    && project
                        .roots
                        .iter()
                        .all(|repo| repo.update(cx, |view, cx| view.can_close(w, cx)))
                    && let Some(action) = action.take()
                {
                    if let Closing::Replace(opened) = action {
                        this.recheck_project(*opened, w, cx, |this, opened, w, cx| {
                            this.finish_close(Closing::Replace(Box::new(opened)), w, cx);
                        });
                    } else {
                        this.finish_close(action, w, cx);
                    }
                }
            });
            true
        });
        false
    }

    fn close_repository(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.request_close(Closing::Project, window, cx);
    }

    fn close_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let projects = cx.global_mut::<Projects>();
        if projects.open.len() > 1 || projects.launcher.is_some() {
            window.remove_window();
        } else {
            projects.open.clear();
            menus(cx);
            self.show_launcher(window, cx);
        }
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(result) = picker.await else { return };
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Some(paths)) => this.open_paths(&paths, window, cx),
                Err(e) => window.push_notification(Notification::error(e.to_string()), cx),
                Ok(None) => {}
            });
        })
        .detach();
    }

    fn create(&self, clone: bool, window: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        let prompt = if clone {
            Form::new(
                tr("Clone Repository", "克隆仓库"),
                tr("Choose Destination…", "选择位置…"),
            )
            .field(tr("Repository URL", "仓库地址"), "")
            .field(tr("Shallow depth (optional)", "浅克隆深度（可选）"), "")
            .check(tr("Include submodules", "递归克隆子模块"), false)
        } else {
            Form::new(
                tr("New Repository", "新建仓库"),
                tr("Choose Destination…", "选择位置…"),
            )
            .field(tr("Folder name", "目录名称"), "project")
        };
        prompt.open(window, cx, move |values, window, cx| {
            let value = &values.fields[0];
            if value.is_empty() {
                return false;
            }
            let name = value
                .trim_end_matches('/')
                .rsplit(['/', ':'])
                .next()
                .unwrap_or("project");
            let name = name.strip_suffix(".git").unwrap_or(name);
            let default_dir = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            let mode = if clone {
                let depth = if values.fields[1].is_empty() {
                    None
                } else {
                    let Some(n) = values.fields[1].parse::<u32>().ok().filter(|n| *n > 0) else {
                        window.push_notification(
                            Notification::error(tr(
                                "Enter a positive depth.",
                                "克隆深度必须为正整数。",
                            )),
                            cx,
                        );
                        return false;
                    };
                    Some(n)
                };
                Launch::Clone(
                    value.clone(),
                    CloneOptions {
                        depth,
                        recursive: values.checks[0],
                    },
                )
            } else {
                Launch::Initialize
            };
            let picker = cx.prompt_for_new_path(&default_dir, Some(name));
            let owner = owner.clone();
            window
                .spawn(cx, async move |cx| {
                    let Ok(result) = picker.await else { return };
                    let _ = owner.update_in(cx, |this, window, cx| match result {
                        Ok(Some(path)) => this.open(path, mode, window, cx),
                        Err(e) => window.push_notification(Notification::error(e.to_string()), cx),
                        Ok(None) => {}
                    });
                })
                .detach();
            true
        });
    }

    fn show_settings(page: Option<settings::Page>, window: &mut Window, cx: &mut App) {
        let project = Projects::for_window(window, cx).map(|p| p.roots[0].read(cx).name.clone());
        settings::show(project, page, window, cx);
    }

    fn titlebar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let loading = cx.global::<Projects>().loading(window);
        let progress = |cx: &App| {
            key_label(tr("Opening…", "正在打开…"), cx)
                .id("opening-project")
                .test_support()
        };
        let Some(project) = Projects::for_window(window, cx) else {
            let style = p.launcher();
            return TitleBar::new()
                .h(px(30.))
                .pl(px(84.))
                .pt(px(3.))
                .pr(px(16.))
                .bg(style.surface)
                .border_color(style.line)
                .child(
                    label(tr("Welcome to Bushlark", "欢迎使用 Bushlark"))
                        .text_color(style.muted.blend(style.ink.opacity(0.30)))
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD),
                )
                .when(loading, |bar| bar.child(progress(cx)))
                .into_any_element();
        };

        let repo = project.workbench.clone();
        let name = project.roots[0].read(cx).name.clone();
        let colors = switcher::project_colors(&project.info.path);
        let trigger = Button::new("project-switcher")
            .ghost()
            .accessibility_label(tr("Switch Project", "切换项目"))
            .tooltip(project.info.path.display().to_string())
            .h(px(30.))
            .px(px(8.))
            .rounded(px(5.))
            .child(
                h_flex()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .text_color(p.ink)
                    .child(switcher::badge(&name, colors))
                    .child(
                        label(name)
                            .max_w((window.viewport_size().width * 0.14).min(px(156.)))
                            .text_ellipsis_middle()
                            .font_weight(FontWeight::NORMAL),
                    )
                    .child(icon(Glyph::ChevronDown).size(px(12.)).text_color(p.muted)),
            );
        let bar = h_flex()
            .size_full()
            .gap(px(8.))
            .pr(px(5.))
            .child(self.project_menu(trigger, cx))
            .child(repo.update(cx, |repo, cx| repo.title_actions(cx)))
            .when(loading, |bar| bar.child(progress(cx)))
            .child(
                title_button(
                    "search-actions",
                    Glyph::Search,
                    crate::shortcuts::hint(
                        tr("Search Everywhere", "全局搜索"),
                        &ShowOperations,
                        cx,
                    ),
                    p,
                )
                .on_click(move |_, w, cx| repo.update(cx, |this, cx| this.quick_actions(w, cx))),
            )
            .child(
                title_button(
                    "settings",
                    Glyph::Settings,
                    tr("Settings  ⌘,", "设置  ⌘,"),
                    p,
                )
                .on_click(|_, w, cx| Self::show_settings(None, w, cx)),
            );

        // The two fades meet at the project icon, even in a wide window.
        let tint = p.project_tint(colors);
        let peak = linear_color_stop(tint, 1.);
        let clear = linear_color_stop(tint.opacity(0.), 0.);
        let glow = h_flex()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .child(
                div()
                    .h_full()
                    .w(px(103.))
                    .bg(linear_gradient(90., clear, peak)),
            )
            .child(
                div()
                    .h_full()
                    .w(px(600.))
                    .bg(linear_gradient(270., clear, peak)),
            );
        div()
            .relative()
            .flex_shrink_0()
            .w_full()
            .h(px(41.))
            .child(glow)
            .child(
                TitleBar::new()
                    .h(px(41.))
                    .pl(px(85.))
                    .pb(px(3.))
                    .border_b_0()
                    .bg(transparent_black())
                    .child(bar),
            )
            .into_any_element()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let title = self.titlebar(window, cx);
        let project = Projects::current(window, cx);
        let launcher = project.is_none();
        let content = match project {
            Some(repo) => repo.into_any_element(),
            None => self.render_launcher(window, cx),
        };
        v_flex()
            .id("workspace")
            .size_full()
            .bg(p.project_frame())
            .text_color(p.ink)
            .text_size(px(13.))
            .font_family(Region::Interface.font(cx))
            .track_focus(&self.focus)
            .key_context("Workspace")
            .when(launcher, |root| {
                root.on_key_down(cx.listener(Self::launcher_key))
            })
            .on_action(|_: &About, w, cx| menu::about(w, cx))
            .on_action(|_: &OpenGuide, w, cx| menu::guide(w, cx))
            .on_action(|_: &Minimize, w, _| w.minimize_window())
            .on_action(|_: &Zoom, w, _| w.zoom_window())
            .on_action(|_: &FullScreen, w, _| w.toggle_fullscreen())
            .on_action(|_: &NextProject, w, cx| menu::cycle_project(true, w, cx))
            .on_action(|_: &PreviousProject, w, cx| menu::cycle_project(false, w, cx))
            .on_action(cx.listener(|this, recent: &OpenRecent, w, cx| {
                if let Some(project) = cx
                    .global::<Projects>()
                    .open
                    .iter()
                    .find(|p| p.info.path == recent.0)
                {
                    Projects::focus(project.window, cx);
                } else {
                    this.open(recent.0.clone(), Launch::Open, w, cx);
                }
            }))
            .on_action(|_: &FetchAll, _, cx| Projects::fetch_all(cx))
            .on_action(cx.listener(|this, _: &Open, w, cx| this.choose(w, cx)))
            .on_action(cx.listener(|this, _: &NewRepo, w, cx| this.create(false, w, cx)))
            .on_action(cx.listener(|this, _: &CloneRepo, w, cx| this.create(true, w, cx)))
            .on_action(cx.listener(|this, _: &ShowLauncher, w, cx| this.launcher(w, cx)))
            .on_action(|_: &ShowSettings, w, cx| Self::show_settings(None, w, cx))
            .on_action(|_: &ShowKeymap, w, cx| {
                Self::show_settings(Some(settings::Page::Keymap), w, cx)
            })
            .on_action(cx.listener(|this, _: &CloseRepo, w, cx| this.close_repository(w, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, w, cx| {
                if Projects::current(w, cx).is_none() {
                    if Projects::can_close(w, false, cx) {
                        w.remove_window();
                    }
                } else {
                    this.close_repository(w, cx);
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, w, cx| {
                this.open_paths(paths.paths(), w, cx);
            }))
            .child(title)
            .child(div().relative().flex_1().min_h_0().w_full().child(content))
    }
}
