use std::path::Path;

use gpui_kit::{
    component::{WindowExt, notification::Notification},
    *,
};

use super::{Opened, Projects, Workspace};
use crate::settings::{Settings, language};
use crate::workbench::Workbench;

impl Workspace {
    pub(super) fn select_root(&self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = Projects::for_window(window, cx) else {
            return;
        };
        let target = project
            .roots
            .iter()
            .find(|view| view.read(cx).session.root() == path)
            .cloned();
        if let Some(view) = target {
            view.update(cx, |repo, cx| {
                repo.project_log = false;
                cx.notify()
            });
            self.activate_root(view, window, cx);
        } else {
            window.push_notification(
                Notification::warning(language(cx)(
                    "Submodule unavailable. Refresh or initialize it first.",
                    "子模块不可用，请先刷新或初始化。",
                )),
                cx,
            );
        }
    }

    pub(super) fn activate_root(
        &self,
        view: Entity<Workbench>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = Projects::for_window(window, cx) else {
            return;
        };
        if project.workbench == view || !project.roots.contains(&view) {
            return;
        }
        let previous = project.workbench.clone();
        previous.update(cx, |old, _| old.active = false);
        let project = cx
            .global_mut::<Projects>()
            .open
            .iter_mut()
            .find(|p| p.window == window.window_handle())
            .unwrap();
        project.workbench = view.clone();
        Projects::select(window, cx);
        view.update(cx, |repo, cx| {
            repo.focus_root(&previous, window, cx);
            repo.sync_log_filters(window, cx);
            repo.refresh(false, window, cx);
            cx.notify();
        });
        cx.notify();
    }

    pub(super) fn rebuild_log(&self, window: &Window, cx: &mut Context<Self>) {
        let Some(project) = Projects::for_window(window, cx) else {
            return;
        };
        if project.roots.len() < 2 {
            return;
        }
        let timeline = project
            .timeline
            .rebuild(&project.roots, &project.hidden_roots, cx);
        let active = project.workbench.clone();
        let current = cx
            .global_mut::<Projects>()
            .open
            .iter_mut()
            .find(|p| p.window == window.window_handle())
            .unwrap();
        current.timeline = std::rc::Rc::new(timeline);
        active.update(cx, |_, cx| cx.notify());
    }

    pub(super) fn sync_modules(
        &self,
        parent: Entity<Workbench>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = Projects::for_window(window, cx).cloned() else {
            return;
        };
        if !project.roots.contains(&parent) {
            return;
        }
        let repo = parent.read(cx);
        let session = repo.session.clone();
        let paths = repo
            .modules
            .iter()
            .filter(|m| m.current_oid.is_some())
            .map(|m| session.root().join(&m.path))
            .collect::<Vec<_>>();
        let new = repo
            .modules
            .iter()
            .filter(|m| m.current_oid.is_some())
            .filter(|m| {
                !project
                    .roots
                    .iter()
                    .any(|v| v.read(cx).session.root() == session.root().join(&m.path))
            })
            .cloned()
            .collect::<Vec<_>>();
        let mut roots = project.roots.clone();
        roots.retain(|view| {
            let child = view.read(cx);
            let root = child.session.root();
            !root.starts_with(session.root())
                || root == session.root()
                || paths.iter().any(|p| root.starts_with(p))
                || child.has_edits(cx)
                || child.has_terminals(cx)
                || child.is_busy()
        });
        if roots.len() != project.roots.len() {
            if !roots.contains(&project.workbench) {
                self.activate_root(parent.clone(), window, cx);
            }
            let project = cx
                .global_mut::<Projects>()
                .open
                .iter_mut()
                .find(|p| p.window == window.window_handle())
                .unwrap();
            project.roots = roots;
            project.hidden_roots.clear();
            self.rebuild_log(window, cx);
        }
        if new.is_empty() {
            cx.notify();
            return;
        }
        let task = cx.background_executor().spawn(async move {
            new.into_iter()
                .map(|module| {
                    let (session, summary) = session.open_submodule(&module)?;
                    Ok::<_, bushlark_core::CommandError>(Opened {
                        common_dir: session.common_dir()?,
                        session,
                        summary,
                        settings_check: Ok(()),
                        remember: None,
                    })
                })
                .collect::<Vec<_>>()
        });
        let parent = parent.downgrade();
        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |this, w, cx| {
                let Some(parent) = parent.upgrade() else {
                    return;
                };
                for result in result {
                    let Some(project) = Projects::for_window(w, cx) else {
                        return;
                    };
                    if !project.roots.contains(&parent) {
                        return;
                    }
                    let opened = match result {
                        Ok(value) => value,
                        Err(error) => {
                            w.push_notification(Notification::warning(error.message), cx);
                            continue;
                        }
                    };
                    let root = opened.session.root();
                    let source = parent.read(cx);
                    if !source.modules.iter().any(|module| {
                        module.current_oid.is_some()
                            && source.session.root().join(&module.path) == root
                    }) || project
                        .roots
                        .iter()
                        .any(|v| v.read(cx).session.root() == root)
                    {
                        continue;
                    }
                    let project_root = project.info.path.clone();
                    cx.global_mut::<Settings>()
                        .repositories
                        .entry(root.to_owned())
                        .or_default();
                    let child = this.make_workbench(opened, project_root, w, cx);
                    let project = cx
                        .global_mut::<Projects>()
                        .open
                        .iter_mut()
                        .find(|p| p.window == w.window_handle())
                        .unwrap();
                    project.roots.push(child.clone());
                    child.update(cx, |repo, cx| repo.refresh(false, w, cx));
                }
                // New roots can arrive while a combined search is already active.
                if let Some(active) = Projects::current(w, cx) {
                    active.update(cx, |repo, cx| repo.sync_log_filters(w, cx));
                }
                this.rebuild_log(w, cx);
                cx.notify();
            });
        })
        .detach();
    }
}
