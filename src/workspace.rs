mod launcher;
mod switcher;
mod windows;

use windows::{Project, Projects, initial_size};

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use bushlark_core::{
    CloneOptions, CommandError, SystemGit, WorktreeSession, WorktreeSummary, clone_with_options,
    initialize_repository,
};
use gpui_kit::component::{
    Sizable, TitleBar, WindowExt, h_flex,
    input::{InputEvent, InputState},
    notification::Notification,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::settings::{self, Recent, Settings, language, save_settings};
use crate::shortcuts::{
    CloneRepo, CloseRepo, CloseTab, FetchAll, NewRepo, Open, ShowLauncher, ShowSettings,
};
use crate::ui::{
    form::Form,
    head_label, key_label,
    theme::{Region, palette},
    tool,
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
            session,
            summary,
            common_dir,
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
    recent_selection: usize,
    recent_scroll: ScrollHandle,
    workbench_sized: bool,
    other_size: Size<Pixels>,
    switcher: switcher::Switcher,
    sequence: u64,
}

impl Workspace {
    fn new(workbench_sized: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        window.set_window_title("Bushlark");
        if !workbench_sized {
            cx.global_mut::<Projects>().launcher = Some(window.window_handle());
        }
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let owner = cx.weak_entity();
        window.on_window_should_close(cx, move |w, cx| {
            owner
                .update(cx, |this, cx| this.request_close(true, w, cx))
                .unwrap_or(true)
        });
        let search = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(
            &search,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.recent_selection = 0;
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
            recent_selection: 0,
            recent_scroll: ScrollHandle::new(),
            workbench_sized,
            other_size: initial_size(!workbench_sized),
            switcher: switcher::Switcher::new(cx),
            sequence: 0,
        }
    }

    fn open(&mut self, path: PathBuf, mode: Launch, window: &mut Window, cx: &mut Context<Self>) {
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
                    Ok(opened) => this.add(opened, ticket == this.sequence, window, cx),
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

    fn add(&mut self, opened: Opened, activate: bool, window: &mut Window, cx: &mut Context<Self>) {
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
        if Projects::current(window, cx).is_some() {
            windows::open_window(Some(opened), activate, window, cx);
        } else {
            let active = window.is_window_active() || crate::driver_mode();
            self.attach(opened, active, window, cx);
        }
    }

    fn attach(
        &mut self,
        opened: Opened,
        activate: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = opened.session.root();
        let writes = cx
            .global::<Projects>()
            .open
            .iter()
            .map(|p| p.workbench.read(cx))
            .find(|repo| repo.common_dir == opened.common_dir)
            .map(|repo| repo.writes.clone())
            .unwrap_or_else(|| Arc::new(Mutex::new(())));
        let info = Recent {
            path: path.to_owned(),
            branch: head_label(&opened.summary.head),
        };
        cx.global_mut::<Settings>()
            .remember(&info.path, info.branch.clone());
        save_settings(window, cx);
        let view = cx.new(|cx| {
            Workbench::new(
                opened.session,
                opened.summary,
                opened.common_dir,
                writes,
                window,
                cx,
            )
        });
        cx.subscribe_in(
            &view,
            window,
            |this, origin, event, window, cx| match event {
                WorkbenchEvent::Open(path) => this.open(path.clone(), Launch::Open, window, cx),
                WorkbenchEvent::Activate => Projects::activate(window, cx),
                WorkbenchEvent::Updated | WorkbenchEvent::HeadChanged => {
                    let origin = origin.read(cx);
                    let root = origin.session.root().to_owned();
                    let common = origin.common_dir.clone();
                    let head = origin.branch.clone();
                    if matches!(event, WorkbenchEvent::HeadChanged)
                        && let Some(entry) = cx
                            .global_mut::<Projects>()
                            .open
                            .iter_mut()
                            .find(|p| p.window == window.window_handle())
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
                    }
                    if matches!(event, WorkbenchEvent::Updated) {
                        let others = cx.global::<Projects>().open.clone();
                        for other in others {
                            let repo = other.workbench.read(cx);
                            if repo.common_dir == common && repo.session.root() != root {
                                other.update(cx, |repo, window, cx| repo.refresh(true, window, cx));
                            }
                        }
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        let handle = window.window_handle();
        let projects = cx.global_mut::<Projects>();
        if projects.launcher == Some(handle) {
            projects.launcher = None;
        }
        projects.open.push(Project {
            window: handle,
            workbench: view.clone(),
            info,
        });
        self.resize_for_page(true, window);
        if activate {
            Projects::select(window, cx);
        }
        view.update(cx, |repo, cx| {
            window.set_window_title(&format!("{} — Bushlark", repo.name));
            repo.focus.focus(window, cx);
            repo.refresh(false, window, cx);
        });
        cx.notify();
    }

    fn resize_for_page(&mut self, workbench: bool, window: &mut Window) {
        if self.workbench_sized == workbench {
            return;
        }
        self.workbench_sized = workbench;
        if !window.is_maximized() && !window.is_fullscreen() {
            let next = std::mem::replace(&mut self.other_size, window.viewport_size());
            window.resize(next);
        } else {
            self.other_size = initial_size(!workbench);
        }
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
        self.resize_for_page(false, window);
        self.recent_selection = 0;
        self.recent_scroll.scroll_to_item(0);
        window.set_window_title("Bushlark");
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn quit(window: &mut Window, cx: &mut App) {
        let can_quit = |window: &mut Window, cx: &mut App| {
            Projects::can_close(window, true, cx)
                && cx.global::<Projects>().open.clone().iter().all(|project| {
                    project
                        .workbench
                        .update(cx, |repo, cx| repo.can_close(window, cx))
                })
        };
        if !can_quit(window, cx) {
            return;
        }
        let projects = &cx.global::<Projects>().open;
        let edits = projects.iter().any(|p| p.workbench.read(cx).has_edits(cx));
        let terminals = projects
            .iter()
            .any(|p| p.workbench.read(cx).has_terminals(cx));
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

    fn request_close(&mut self, native: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !Projects::can_close(window, false, cx) {
            return false;
        }
        let Some(repo) = Projects::current(window, cx) else {
            return true;
        };
        if !repo.update(cx, |view, cx| view.can_close(window, cx)) {
            return false;
        }
        let edits = repo.read(cx).has_edits(cx);
        let terminals = repo.read(cx).has_terminals(cx);
        if !edits && !terminals {
            return true;
        }
        let tr = language(cx);
        let owner = cx.weak_entity();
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
        .note(repo.read(cx).session.root().display().to_string())
        .danger()
        .open(window, cx, move |_, w, cx| {
            let _ = owner.update(cx, |this, cx| {
                if Projects::current(w, cx).as_ref() == Some(&repo)
                    && Projects::can_close(w, false, cx)
                    && repo.update(cx, |view, cx| view.can_close(w, cx))
                {
                    if native {
                        w.remove_window();
                    } else {
                        this.close_project(w, cx);
                    }
                }
            });
            true
        });
        false
    }

    fn close_repository(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if Projects::current(window, cx).is_some() && self.request_close(false, window, cx) {
            self.close_project(window, cx);
        }
    }

    fn close_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let projects = cx.global_mut::<Projects>();
        if projects.open.len() > 1 || projects.launcher.is_some() {
            window.remove_window();
        } else {
            projects.open.clear();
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
                Ok(Some(paths)) => {
                    for path in paths {
                        this.open(path, Launch::Open, window, cx);
                    }
                }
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

    fn titlebar(&self, window: &mut Window, cx: &mut Context<Self>) -> TitleBar {
        let tr = language(cx);
        let p = palette(cx);
        let mut bar = h_flex()
            .size_full()
            .gap(px(8.))
            .pr_2()
            .child(self.project_menu(window, cx));
        let project = Projects::current(window, cx);
        if let Some(repo) = &project {
            bar = bar.child(repo.update(cx, |repo, cx| repo.title_actions(window, cx)));
        }
        if cx.global::<Projects>().loading(window) {
            bar = bar.child(
                key_label(tr("Opening…", "正在打开…"), cx)
                    .id("opening-project")
                    .test_support(),
            );
        }
        bar = bar.child(div().flex_1());
        if let Some(repo) = project {
            bar = bar.child(
                tool(
                    "search-actions",
                    Glyph::Search,
                    tr("Search Everywhere  ⌃V", "全局搜索  ⌃V"),
                )
                .with_size(px(26.))
                .size(px(30.))
                .icon(crate::ui::icon(Glyph::Search).text_color(p.muted))
                .on_click(move |_, w, cx| repo.update(cx, |this, cx| this.quick_actions(w, cx))),
            );
        }
        TitleBar::new().h(px(40.)).bg(p.chrome).child(
            bar.child(
                tool("settings", Glyph::Settings, tr("Settings  ⌘,", "设置  ⌘,"))
                    .with_size(px(26.))
                    .size(px(30.))
                    .icon(crate::ui::icon(Glyph::Settings).text_color(p.muted))
                    .on_click(|_, w, cx| settings::show(w, cx)),
            ),
        )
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
            .bg(p.chrome)
            .text_color(p.ink)
            .text_size(px(13.))
            .font_family(Region::Interface.font(cx))
            .track_focus(&self.focus)
            .key_context("Workspace")
            .when(launcher, |root| {
                root.on_key_down(cx.listener(Self::launcher_key))
            })
            .on_action(|_: &FetchAll, _, cx| Projects::fetch_all(cx))
            .on_action(cx.listener(|this, _: &Open, w, cx| this.choose(w, cx)))
            .on_action(cx.listener(|this, _: &NewRepo, w, cx| this.create(false, w, cx)))
            .on_action(cx.listener(|this, _: &CloneRepo, w, cx| this.create(true, w, cx)))
            .on_action(cx.listener(|this, _: &ShowLauncher, w, cx| this.launcher(w, cx)))
            .on_action(|_: &ShowSettings, w, cx| settings::show(w, cx))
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
                for path in paths.paths() {
                    this.open(path.clone(), Launch::Open, w, cx);
                }
            }))
            .child(title)
            .child(div().relative().flex_1().min_h_0().w_full().child(content))
    }
}
