mod launcher;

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
    menu::DropdownMenu,
    notification::Notification,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::features::settings;
use crate::shared::{shortcuts::*, *};
use crate::widgets::workbench::{Workbench, WorkbenchEvent};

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

pub fn initial_size(workbench: bool) -> Size<Pixels> {
    if workbench {
        size(px(1160.), px(760.))
    } else {
        size(px(800.), px(650.))
    }
}

pub struct Workspace {
    focus: FocusHandle,
    search: Entity<InputState>,
    recent_selection: usize,
    recent_scroll: ScrollHandle,
    workbench_sized: bool,
    other_size: Size<Pixels>,
    repositories: Vec<Entity<Workbench>>,
    active: Option<usize>,
    pending: usize,
    sequence: u64,
}

impl Workspace {
    pub fn new(paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let owner = cx.weak_entity();
        window.on_window_should_close(cx, move |w, cx| {
            owner
                .update(cx, |this, cx| this.request_exit(w, cx))
                .unwrap_or(true)
        });
        let owner = cx.weak_entity();
        let handle = window.window_handle();
        App::on_action(cx, move |_: &Quit, cx| {
            let owner = owner.clone();
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, w, cx| {
                    if owner
                        .update(cx, |this, cx| this.request_exit(w, cx))
                        .unwrap_or(true)
                    {
                        cx.quit();
                    }
                });
            });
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
            if window.is_window_active()
                && let Some(index) = this.active
            {
                this.repositories[index].update(cx, |repo, cx| repo.refresh(false, window, cx));
            }
        })
        .detach();
        if let Some(error) = cx.global::<Settings>().load_error.clone() {
            window.push_notification(Notification::error(error), cx);
        }
        let mut workspace = Self {
            focus,
            search,
            recent_selection: 0,
            recent_scroll: ScrollHandle::new(),
            workbench_sized: !paths.is_empty(),
            other_size: initial_size(paths.is_empty()),
            repositories: vec![],
            active: None,
            pending: 0,
            sequence: 0,
        };
        for path in paths {
            workspace.open(path, Launch::Open, window, cx);
        }
        workspace
    }

    fn open(&mut self, path: PathBuf, mode: Launch, window: &mut Window, cx: &mut Context<Self>) {
        self.sequence += 1;
        self.pending += 1;
        cx.notify();
        let ticket = self.sequence;
        let id = format!("worktree-{ticket}");
        let task = cx
            .background_executor()
            .spawn(async move { Opened::open(id, path, mode) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.pending -= 1;
                match result {
                    Ok(opened) => this.add(
                        opened,
                        ticket == this.sequence || this.active.is_none(),
                        window,
                        cx,
                    ),
                    Err(error) => {
                        if this.pending == 0 && this.active.is_none() {
                            this.resize_for_page(false, window);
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
        if let Some(index) = self
            .repositories
            .iter()
            .position(|repo| repo.read(cx).session.root() == path)
        {
            if activate {
                self.activate(index, window, cx);
            }
            return;
        }
        let writes = self
            .repositories
            .iter()
            .map(|repo| repo.read(cx))
            .find(|repo| repo.common_dir == opened.common_dir)
            .map(|repo| repo.writes.clone())
            .unwrap_or_else(|| Arc::new(Mutex::new(())));
        cx.global_mut::<Settings>()
            .remember(path, head_label(&opened.summary.head));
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
                WorkbenchEvent::Activate => {
                    if let Some(index) =
                        this.repositories.iter().position(|entity| entity == origin)
                    {
                        this.activate(index, window, cx);
                    }
                }
                WorkbenchEvent::Updated | WorkbenchEvent::HeadChanged => {
                    let origin = origin.read(cx);
                    let root = origin.session.root().to_owned();
                    let common = origin.common_dir.clone();
                    let head = origin.branch.clone();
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
                        for other in &this.repositories {
                            if other.read(cx).common_dir == common
                                && other.read(cx).session.root() != root
                            {
                                other.update(cx, |repo, cx| repo.refresh(true, window, cx));
                            }
                        }
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        self.repositories.push(view);
        if activate {
            self.activate(self.repositories.len() - 1, window, cx);
        }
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

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.resize_for_page(true, window);
        if let Some(current) = self.active.and_then(|i| self.repositories.get(i)) {
            current.update(cx, |repo, _| repo.active = false);
        }
        self.active = Some(index);
        self.repositories[index].update(cx, |repo, cx| {
            repo.active = true;
            window.set_window_title(&format!("{} — Bushlark", repo.name));
            repo.focus.focus(window, cx);
            repo.refresh(false, window, cx);
        });
        cx.notify();
    }

    fn fetch_all(&self, w: &mut Window, cx: &mut Context<Self>) {
        let mut seen = std::collections::HashSet::new();
        for repo in &self.repositories {
            if seen.insert(repo.read(cx).common_dir.clone()) {
                repo.update(cx, |repo, cx| repo.fetch_remotes(w, cx));
            }
        }
    }

    fn launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(current) = self.active.and_then(|i| self.repositories.get(i)) {
            current.update(cx, |repo, _| repo.active = false);
        }
        self.active = None;
        self.resize_for_page(false, window);
        self.recent_selection = 0;
        self.recent_scroll.scroll_to_item(0);
        window.set_window_title("Bushlark");
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn request_exit(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self
            .repositories
            .iter()
            .any(|repo| !repo.update(cx, |repo, cx| repo.can_close(window, cx)))
        {
            return false;
        }
        if !self
            .repositories
            .iter()
            .any(|repo| repo.read(cx).has_edits(cx))
        {
            return true;
        }
        let tr = language(cx);
        Form::new(
            tr(
                "Discard unsaved edits and quit?",
                "放弃未保存的编辑并退出？",
            ),
            tr("Quit", "退出"),
        )
        .danger()
        .open(window, cx, |_, _, cx| {
            cx.quit();
            true
        });
        false
    }

    fn close(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let repo = self.repositories[index].clone();
        if !repo.update(cx, |repo, cx| repo.can_close(window, cx)) {
            return;
        }
        if repo.read(cx).has_edits(cx) {
            let tr = language(cx);
            let owner = cx.weak_entity();
            Form::new(
                tr("Discard unsaved edits?", "放弃未保存的编辑？"),
                tr("Close Repository", "关闭仓库"),
            )
            .note(repo.read(cx).name.clone())
            .danger()
            .open(window, cx, move |_, w, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if let Some(i) = this.repositories.iter().position(|other| *other == repo) {
                        this.remove(i, w, cx);
                    }
                });
                true
            });
            return;
        }
        self.remove(index, window, cx);
    }

    fn remove(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.repositories.remove(index);
        match self.active {
            Some(active) if active == index && !self.repositories.is_empty() => {
                self.activate(index.min(self.repositories.len() - 1), window, cx);
            }
            Some(active) if active == index => self.launcher(window, cx),
            Some(active) if active > index => self.active = Some(active - 1),
            _ => {}
        }
        cx.notify();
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
        let owner = cx.weak_entity();
        let mut bar = h_flex()
            .size_full()
            .gap_1()
            .pr_2()
            .child(
                tool(
                    "repositories",
                    Glyph::PanelsTopLeft,
                    tr("Repositories", "仓库"),
                )
                .on_click(cx.listener(|this, _, w, cx| this.launcher(w, cx))),
            )
            .child(
                tool("open-menu", Glyph::Plus, tr("Open or create", "打开或新建")).dropdown_menu(
                    move |menu, _, _| {
                        menu.item(menu_item(
                            &owner,
                            tr("Open…", "打开…"),
                            |this, w, cx| this.choose(w, cx),
                        ))
                        .item(menu_item(
                            &owner,
                            tr("New Repository…", "新建仓库…"),
                            |this, w, cx| this.create(false, w, cx),
                        ))
                        .item(menu_item(
                            &owner,
                            tr("Clone…", "克隆…"),
                            |this, w, cx| this.create(true, w, cx),
                        ))
                    },
                ),
            );
        if self.repositories.is_empty() {
            bar = bar.child(
                label("Bushlark")
                    .text_color(p.ink)
                    .font_weight(FontWeight::SEMIBOLD),
            );
        } else {
            let width = ((f32::from(window.viewport_size().width) - 580.)
                / self.repositories.len() as f32)
                .clamp(74., 190.);
            let tabs = h_flex()
                .id("repo-tabs")
                .overflow_x_scroll()
                .max_w(relative(0.45))
                .gap_1()
                .children(self.repositories.iter().enumerate().map(|(i, repo)| {
                    let name = repo.read(cx).name.clone();
                    h_flex()
                        .id(("repo", i))
                        .px_2()
                        .gap_1()
                        .h(px(26.))
                        .min_w(px(66.))
                        .max_w(px(width))
                        .rounded(px(6.))
                        .when(self.active == Some(i), |el| el.bg(p.surface))
                        .hover(|el| el.bg(p.hover))
                        .cursor_pointer()
                        .child(icon(Glyph::FolderGit2))
                        .child(
                            label(name)
                                .flex_1()
                                .id(("repository-name", i))
                                .test_support(),
                        )
                        .on_click(cx.listener(move |this, _, w, cx| this.activate(i, w, cx)))
                        .child(
                            tool(
                                ("close-repo", i),
                                Glyph::X,
                                tr("Close Repository", "关闭仓库"),
                            )
                            .xsmall()
                            .on_click(cx.listener(
                                move |this, _, w, cx| {
                                    cx.stop_propagation();
                                    this.close(i, w, cx)
                                },
                            )),
                        )
                }));
            bar = bar.child(tabs);
        }
        if let Some(index) = self.active {
            bar = bar.child(
                self.repositories[index].update(cx, |repo, cx| repo.title_actions(window, cx)),
            );
        }
        if self.pending > 0 {
            bar = bar.child(key_label(tr("Opening…", "正在打开…"), cx));
        }
        TitleBar::new().bg(p.chrome).child(
            bar.child(div().flex_1()).child(
                tool("settings", Glyph::Settings, tr("Settings  ⌘,", "设置  ⌘,"))
                    .on_click(|_, w, cx| settings::show(w, cx)),
            ),
        )
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let title = self.titlebar(window, cx);
        let content = match self.active {
            Some(index) => self.repositories[index].clone().into_any_element(),
            None => self.render_launcher(window, cx),
        };
        v_flex()
            .id("workspace")
            .size_full()
            .bg(p.chrome)
            .text_color(p.ink)
            .text_size(px(13.))
            .font_family(prefs(cx).font(Region::Interface))
            .track_focus(&self.focus)
            .key_context("Workspace")
            .when(self.active.is_none(), |root| {
                root.on_key_down(cx.listener(Self::launcher_key))
            })
            .on_action(cx.listener(|this, _: &FetchAll, w, cx| this.fetch_all(w, cx)))
            .on_action(cx.listener(|this, _: &Open, w, cx| this.choose(w, cx)))
            .on_action(cx.listener(|this, _: &NewRepo, w, cx| this.create(false, w, cx)))
            .on_action(cx.listener(|this, _: &CloneRepo, w, cx| this.create(true, w, cx)))
            .on_action(cx.listener(|this, _: &ShowLauncher, w, cx| this.launcher(w, cx)))
            .on_action(|_: &ShowSettings, w, cx| settings::show(w, cx))
            .on_action(cx.listener(|this, _: &CloseRepo, w, cx| {
                if let Some(i) = this.active {
                    this.close(i, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &CloseTab, w, cx| {
                if let Some(i) = this.active {
                    this.close(i, w, cx)
                } else if this.request_exit(w, cx) {
                    w.remove_window()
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
