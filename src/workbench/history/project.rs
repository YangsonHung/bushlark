use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashSet},
    path::PathBuf,
    rc::Rc,
};

use bushlark_core::RowEdge;
use gpui_kit::*;

use crate::{
    workbench::{Workbench, WorkbenchEvent},
    workspace::Projects,
};

pub(in crate::workbench) struct ProjectRow {
    pub root: usize,
    pub index: usize,
    pub offset: usize,
    pub through: Vec<usize>,
}

// Keep each repository's topological order and its own graph lanes. Even if
// two repositories share commit IDs, neither becomes a parent of the other.
#[derive(Default)]
pub(crate) struct ProjectLog {
    pub(in crate::workbench) rows: Vec<ProjectRow>,
    pub(in crate::workbench) next_root: Option<usize>,
    pub(in crate::workbench) last_lane: usize,
    pub(in crate::workbench) scroll: UniformListScrollHandle,
}

impl ProjectLog {
    fn position(&self, root: usize, index: usize) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.root == root && row.index == index)
    }

    pub fn rebuild(
        &self,
        roots: &[Entity<Workbench>],
        hidden: &HashSet<PathBuf>,
        cx: &App,
    ) -> Self {
        let logs = roots
            .iter()
            .map(|view| &view.read(cx).log)
            .collect::<Vec<_>>();
        let mut offsets = Vec::with_capacity(logs.len());
        let mut heap = BinaryHeap::new();
        let mut columns = 0;
        for (root, log) in logs.iter().enumerate() {
            offsets.push(columns);
            if hidden.contains(roots[root].read(cx).session.root()) {
                continue;
            }
            if let Some(first) = log.rows().first() {
                heap.push((first.committed_at, Reverse(root), 0));
                columns += log.last_lane + 1;
            }
        }

        let mut result = Self {
            scroll: self.scroll.clone(),
            last_lane: columns.saturating_sub(1),
            ..Self::default()
        };
        let mut lanes = vec![Vec::<usize>::new(); logs.len()];
        while let Some((_, Reverse(root), index)) = heap.pop() {
            let log = logs[root];
            let offset = offsets[root];
            lanes[root].clear();
            let through = lanes.iter().flatten().copied().collect();
            result.rows.push(ProjectRow {
                root,
                index,
                offset,
                through,
            });
            for edge in &log.rows()[index].segments {
                if edge.to_edge == RowEdge::Bottom {
                    lanes[root].push(offset + edge.to_column);
                }
            }
            if let Some(next) = log.rows().get(index + 1) {
                heap.push((next.committed_at, Reverse(root), index + 1));
            } else if log.page.as_ref().is_some_and(|page| !page.exhausted) && log.error.is_none() {
                // The next unseen commit might be newer than the next heap item.
                result.next_root = Some(root);
                break;
            }
        }
        result
    }
}

impl Workbench {
    pub(super) fn reveal_project_commit(&self, cx: &Context<Self>) {
        if let Some(log) = self.combined_log(cx)
            && let Some(index) = self.log.selected
            && let Some(root) = Projects::roots(cx)
                .iter()
                .position(|view| view == &cx.entity())
            && let Some(pos) = log.position(root, index)
        {
            log.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
        }
    }

    pub(super) fn project_log_key(
        &mut self,
        project: &ProjectLog,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let roots = Projects::roots(cx);
        let selected = roots
            .iter()
            .position(|view| view == &cx.entity())
            .and_then(|root| project.position(root, self.log.selected?));
        let current = selected.unwrap_or(0);
        let last = project.rows.len().saturating_sub(1);
        let pos = match event.keystroke.key.as_str() {
            "up" => current.saturating_sub(1),
            "down" => selected.map_or(0, |i| i + 1).min(last),
            "home" => 0,
            "end" => last,
            "pageup" => current.saturating_sub(15),
            "pagedown" => (current + 15).min(last),
            _ => return false,
        };
        if let Some(row) = project.rows.get(pos) {
            let target = &roots[row.root];
            if target == &cx.entity() {
                self.select_commit(row.index, event.keystroke.modifiers.shift, w, cx);
            } else {
                target.update(cx, |repo, cx| {
                    repo.show_log(w, cx);
                    repo.select_commit(row.index, false, w, cx);
                    cx.emit(WorkbenchEvent::Activate);
                });
            }
            project.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
        }
        true
    }

    pub(in crate::workbench) fn combined_log(&self, cx: &App) -> Option<Rc<ProjectLog>> {
        if !self.project_log
            || self.active_log != 0
            || self.log.scope.is_some()
            || self.log.filters.all_branches
            || self.log.filters.path.is_some()
        {
            return None;
        }
        cx.global::<Projects>()
            .open
            .iter()
            .find(|project| project.info.path == self.project_root && project.roots.len() > 1)
            .map(|project| project.timeline.clone())
    }

    // A project query has one visible search field, but each Git session owns
    // its filter cursor and its own set of bookmarked objects.
    pub(crate) fn sync_log_filters(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.combined_log(cx).is_none() {
            return;
        }
        for root in Projects::roots(cx) {
            if root == cx.entity() {
                continue;
            }
            root.update(cx, |view, cx| {
                // Preserve an independent search tab before using this root in the timeline.
                view.activate_log(0, w, cx);
                view.project_log = true;
                if view.log.scope.take().is_none()
                    && view.log.filters == self.log.filters
                    && view.log.bookmarks_only == self.log.bookmarks_only
                {
                    return;
                }
                view.log.filters.clone_from(&self.log.filters);
                view.log.bookmarks_only = self.log.bookmarks_only;
                view.log.selected = None;
                view.log.restore_selection = None;
                let text = view.log.filters.text.clone();
                view.log
                    .search
                    .update(cx, |input, cx| input.set_value(text, w, cx));
                view.load_log(false, w, cx);
            });
        }
    }

    pub(super) fn hidden_roots<'a>(&self, cx: &'a App) -> Option<&'a HashSet<PathBuf>> {
        self.combined_log(cx)?;
        cx.global::<Projects>()
            .open
            .iter()
            .find(|project| project.info.path == self.project_root)
            .map(|project| &project.hidden_roots)
    }

    pub(super) fn root_filter_label(&self, cx: &Context<Self>) -> Option<String> {
        let hidden = self.hidden_roots(cx)?;
        if hidden.is_empty() {
            return None;
        }
        let mut labels = Vec::new();
        for view in Projects::roots(cx) {
            let repo = if view == cx.entity() {
                self
            } else {
                view.read(cx)
            };
            if !hidden.contains(repo.session.root()) {
                labels.push(repo.root_label());
            }
        }
        Some(labels.join(", "))
    }

    pub(super) fn set_log_roots(
        &mut self,
        hidden: HashSet<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = cx
            .global_mut::<Projects>()
            .open
            .iter_mut()
            .find(|project| project.window == w.window_handle())
        else {
            return;
        };
        project.hidden_roots = hidden;
        if self.combined_log(cx).is_none() {
            // A repository subset uses the shared timeline. Keep author, date
            // and message filters, but leave a single branch or file history.
            let mut filters = self.log.filters.clone();
            filters.path = None;
            filters.lines = None;
            filters.follow = false;
            filters.all_branches = false;
            let bookmarks_only = self.log.bookmarks_only;
            self.activate_log(0, w, cx);
            self.project_log = true;
            self.log.scope = None;
            self.log.filters = filters;
            self.log.bookmarks_only = bookmarks_only;
            let text = self.log.filters.text.clone();
            self.log
                .search
                .update(cx, |input, cx| input.set_value(text, w, cx));
            self.load_log(false, w, cx);
        }
        if self
            .hidden_roots(cx)
            .is_some_and(|hidden| hidden.contains(self.session.root()))
        {
            self.log.selected = None;
            self.log.details = None;
            self.log.identity = None;
            self.log.file = None;
            self.log.compare = None;
        }
        cx.emit(WorkbenchEvent::HistoryChanged);
        cx.notify();
    }
}
