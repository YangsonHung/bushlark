use std::{collections::HashSet, path::PathBuf};

use gpui_kit::component::{TitleBar, WindowExt, notification::Notification};
use gpui_kit::*;

use super::{Opened, Workspace};
use crate::settings::{Recent, language};
use crate::shortcuts::Quit;
use crate::workbench::Workbench;

#[derive(Clone)]
pub(super) struct Project {
    pub window: AnyWindowHandle,
    pub workbench: Entity<Workbench>,
    pub info: Recent,
}

#[derive(Default)]
pub(super) struct Projects {
    pub open: Vec<Project>,
    pub launcher: Option<AnyWindowHandle>,
    pub opening: HashSet<PathBuf>,
    pub pending: HashSet<(AnyWindowHandle, u64)>,
}

impl Global for Projects {}

impl Projects {
    pub fn loading(&self, window: &Window) -> bool {
        self.pending
            .iter()
            .any(|(origin, _)| *origin == window.window_handle())
    }

    pub fn can_close(window: &mut Window, quit: bool, cx: &mut App) -> bool {
        let projects = cx.global::<Self>();
        let waiting = if quit {
            !projects.pending.is_empty() || !projects.opening.is_empty()
        } else {
            projects.loading(window)
        };
        if waiting {
            let tr = language(cx);
            window.push_notification(
                Notification::warning(tr(
                    "Wait for the repository to finish opening.",
                    "请等待仓库打开完成。",
                )),
                cx,
            );
        }
        !waiting
    }

    pub fn current(window: &Window, cx: &App) -> Option<Entity<Workbench>> {
        cx.global::<Self>()
            .open
            .iter()
            .find(|project| project.window == window.window_handle())
            .map(|project| project.workbench.clone())
    }

    pub fn select(window: &mut Window, cx: &mut App) {
        let handle = window.window_handle();
        for project in cx.global::<Self>().open.clone() {
            let selected = project.window == handle;
            if project.workbench.read(cx).active != selected {
                project
                    .workbench
                    .update(cx, |repo, _| repo.active = selected);
            }
        }
    }

    pub fn activate(window: &mut Window, cx: &mut App) {
        Self::select(window, cx);
        if !crate::driver_mode() {
            window.activate_window();
        }
    }

    pub fn focus(handle: AnyWindowHandle, cx: &mut App) {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| Self::activate(window, cx));
        });
    }

    pub fn fetch_all(cx: &mut App) {
        let mut seen = HashSet::new();
        for project in cx.global::<Self>().open.clone() {
            if seen.insert(project.workbench.read(cx).common_dir.clone()) {
                project.update(cx, |repo, w, cx| repo.fetch_remotes(w, cx));
            }
        }
    }
}

impl Project {
    pub fn update(
        &self,
        cx: &mut App,
        action: impl FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
    ) {
        let handle = self.window;
        let view = self.workbench.downgrade();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = view.update(cx, |repo, cx| action(repo, window, cx));
            });
        });
    }
}

pub(super) fn initial_size(workbench: bool) -> Size<Pixels> {
    if workbench {
        size(px(1160.), px(760.))
    } else {
        size(px(800.), px(650.))
    }
}

pub(super) fn options(workbench: bool, focus: bool, check: bool, cx: &App) -> WindowOptions {
    let show = !check && !crate::driver_mode();
    let dimensions = initial_size(workbench);
    WindowOptions {
        show,
        focus: show && focus,
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None, dimensions, cx,
        ))),
        window_min_size: Some(size(px(760.), px(480.))),
        titlebar: Some(TitlebarOptions {
            traffic_light_position: Some(point(px(9.), px(13.))),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

pub(super) fn open_window(opened: Option<Opened>, focus: bool, origin: &Window, cx: &mut App) {
    let path = opened.as_ref().map(|o| o.session.root().to_path_buf());
    if let Some(root) = &path {
        cx.global_mut::<Projects>().opening.insert(root.clone());
    }
    let options = options(opened.is_some(), focus, false, cx);
    let parent = origin.window_handle();
    let create = gpui_kit::open_window(options, cx, move |window, cx| {
        let view = cx.new(|cx| Workspace::new(opened.is_some(), window, cx));
        if let Some(opened) = opened {
            view.update(cx, |this, cx| this.attach(opened, focus, window, cx));
        }
        view
    });
    cx.spawn(async move |cx| {
        let result = create.await;
        cx.update(|cx| {
            if let Some(path) = path {
                cx.global_mut::<Projects>().opening.remove(&path);
            }
            match result {
                Err(error) => {
                    let _ = parent.update(cx, |_, window, cx| {
                        window.push_notification(Notification::error(error.to_string()), cx)
                    });
                }
                Ok((handle, _)) if !focus && !crate::driver_mode() => {
                    if let Some(active) = cx.active_window()
                        && active != handle
                    {
                        let _ = active.update(cx, |_, window, _| window.activate_window());
                    }
                }
                Ok(_) => {}
            }
        });
    })
    .detach();
}

pub(super) fn init(cx: &mut App) {
    cx.set_global(Projects::default());
    cx.on_window_closed(|cx, id| {
        let projects = cx.global_mut::<Projects>();
        projects
            .open
            .retain(|project| project.window.window_id() != id);
        if projects.launcher.is_some_and(|w| w.window_id() == id) {
            projects.launcher = None;
        }
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    App::on_action(cx, |_: &Quit, cx| {
        cx.defer(|cx| {
            let projects = cx.global::<Projects>();
            let active = cx.active_window();
            let handle = active
                .filter(|w| {
                    projects.launcher == Some(*w) || projects.open.iter().any(|p| p.window == *w)
                })
                .or_else(|| {
                    projects
                        .open
                        .iter()
                        .find(|p| p.workbench.read(cx).active)
                        .map(|p| p.window)
                })
                .or(projects.launcher)
                .or_else(|| projects.open.first().map(|p| p.window));
            if let Some(handle) = handle {
                let _ = handle.update(cx, |_, w, cx| Workspace::quit(w, cx));
            }
        });
    });
}
