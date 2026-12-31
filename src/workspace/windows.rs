use std::{collections::HashSet, path::PathBuf};

use gpui_kit::component::{TitleBar, WindowExt, notification::Notification};
use gpui_kit::*;

use super::{Opened, Workspace};
use crate::settings::{Recent, Settings, language};
use crate::shortcuts::{self, Quit};
use crate::workbench::Workbench;

#[derive(Clone)]
pub(crate) struct Project {
    pub window: AnyWindowHandle,
    // The first root owns the project. The active workbench can be a submodule.
    pub roots: Vec<Entity<Workbench>>,
    pub timeline: std::rc::Rc<crate::workbench::ProjectLog>,
    pub hidden_roots: HashSet<PathBuf>,
    pub workbench: Entity<Workbench>,
    pub info: Recent,
}

#[derive(Default)]
pub(crate) struct Projects {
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
        Self::for_window(window, cx).map(|project| project.workbench.clone())
    }

    pub fn for_window<'a>(window: &Window, cx: &'a App) -> Option<&'a Project> {
        cx.global::<Self>()
            .open
            .iter()
            .find(|p| p.window == window.window_handle())
    }

    pub fn roots(cx: &Context<Workbench>) -> Vec<Entity<Workbench>> {
        let current = cx.entity();
        cx.global::<Self>()
            .open
            .iter()
            .find(|project| project.roots.contains(&current))
            .map(|project| project.roots.clone())
            .unwrap_or_default()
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
            for view in &project.roots {
                if seen.insert(view.read(cx).common_dir.clone()) {
                    project.update(view, cx, |repo, w, cx| repo.fetch_remotes(w, cx));
                }
            }
        }
    }
}

impl Project {
    pub fn update(
        &self,
        view: &Entity<Workbench>,
        cx: &mut App,
        action: impl FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
    ) {
        let handle = self.window;
        let view = view.downgrade();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = view.update(cx, |repo, cx| action(repo, window, cx));
            });
        });
    }
}

fn initial_size(workbench: bool) -> Size<Pixels> {
    if workbench {
        size(px(1520.), px(910.))
    } else {
        size(px(824.), px(650.))
    }
}

fn page_bounds(
    visible: Bounds<Pixels>,
    workbench: bool,
    saved: Option<Bounds<Pixels>>,
) -> Bounds<Pixels> {
    let Some(mut bounds) = saved else {
        let size = initial_size(workbench).min(&visible.size);
        return Bounds::centered_at(visible.center(), size);
    };
    bounds.size = bounds.size.min(&visible.size);
    let last_origin = visible.bottom_right() - Point::from(bounds.size);
    bounds.origin = bounds.origin.clamp(&visible.origin, &last_origin);
    bounds
}

pub(super) fn restore_page(
    window: &mut Window,
    cx: &App,
    workbench: bool,
    saved: Option<Bounds<Pixels>>,
) {
    let Some(display) = window.display(cx).or_else(|| cx.primary_display()) else {
        return;
    };
    let target = page_bounds(display.visible_bounds(), workbench, saved);

    #[cfg(target_os = "macos")]
    {
        let view = crate::ui::macos::native_view(window);
        let native = view.window().expect("attached GPUI view");
        let current = window.bounds();
        let mut frame = native.frame();
        // GPUI measures from the screen's top left, AppKit from the bottom left.
        frame.origin.x += f64::from(target.left() - current.left());
        frame.origin.y += f64::from(current.bottom() - target.bottom());
        frame.size.width = f64::from(target.size.width);
        frame.size.height = f64::from(target.size.height);
        // AppKit delivers resize callbacks synchronously. Finish this GPUI update first.
        cx.foreground_executor()
            .spawn(async move {
                native.setFrame_display(frame, true);
            })
            .detach();
    }
    #[cfg(not(target_os = "macos"))]
    window.resize(target.size);
}

pub(super) fn traffic_lights(workbench: bool) -> Point<Pixels> {
    if workbench {
        point(px(13.), px(12.))
    } else {
        point(px(9.), px(9.))
    }
}

pub(super) fn options(workbench: bool, focus: bool, check: bool, cx: &App) -> WindowOptions {
    let show = !check && !crate::driver_mode();
    let dimensions = initial_size(workbench);
    let display_id = cx.active_display().map(|display| display.id());
    WindowOptions {
        show,
        focus: show && focus,
        display_id,
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            display_id, dimensions, cx,
        ))),
        window_min_size: Some(size(px(760.), px(480.))),
        titlebar: Some(TitlebarOptions {
            traffic_light_position: Some(traffic_lights(workbench)),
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
        shortcuts::menus(cx);
        let remaining = cx.windows();
        if remaining.is_empty()
            || (remaining.len() == 1
                && cx.global::<Settings>().preview_window() == remaining.first().copied())
        {
            cx.quit();
        }
    })
    .detach();
    App::on_action(cx, |_: &shortcuts::Hide, cx| cx.hide());
    App::on_action(cx, |_: &shortcuts::HideOthers, cx| cx.hide_other_apps());
    App::on_action(cx, |_: &shortcuts::ShowAll, cx| cx.unhide_other_apps());
    App::on_action(cx, |_: &shortcuts::CheckReleases, cx| {
        cx.open_url("https://github.com/YangsonHung/bushlark/releases")
    });
    App::on_action(cx, |_: &shortcuts::ReportIssue, cx| {
        cx.open_url("https://github.com/YangsonHung/bushlark/issues/new")
    });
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

#[cfg(test)]
mod tests {
    use super::{initial_size, page_bounds};
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn page_switch_centers_first_open_and_keeps_restored_frames_visible() {
        let display = Bounds::new(point(px(0.), px(39.)), size(px(1710.), px(1019.)));
        let first = page_bounds(display, true, None);
        assert_eq!(first.center(), display.center());
        assert_eq!(first.size, initial_size(true));

        let moved = Bounds::new(point(px(180.), px(230.)), size(px(1280.), px(730.)));
        assert_eq!(page_bounds(display, true, Some(moved)), moved);
        let small = Bounds::new(point(px(60.), px(30.)), size(px(1200.), px(800.)));
        assert_eq!(page_bounds(small, true, None), small);
        let fitted = page_bounds(small, true, Some(moved));
        assert_eq!(fitted.size, size(px(1200.), px(730.)));
        assert_eq!(fitted.bottom_right(), small.bottom_right());
    }
}
