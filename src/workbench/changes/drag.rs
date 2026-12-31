use std::{collections::HashSet, rc::Rc};

use bushlark_core::{ChangeAction, WorktreeSnapshot};
use gpui_kit::{component::scroll::AutoScroll, prelude::FluentBuilder, *};

use super::{
    groups::{Group, Layer, Tree},
    tree::{ROW_HEIGHT, Scope},
};
use crate::{
    settings::{Settings, prefs},
    ui::theme::{Region, palette},
    workbench::Workbench,
};

#[derive(Clone)]
pub(super) struct ChangeDrag {
    owner: WeakEntity<Workbench>,
    tree: Rc<Tree>,
    row: usize,
}

pub(super) struct DragPreview {
    source: ChangeDrag,
    indices: Vec<usize>,
    destinations: Vec<usize>,
    scrolling: AutoScroll,
    window: WindowId,
    _cancel: Subscription,
}

impl ChangeDrag {
    pub(super) fn new(tree: &Rc<Tree>, row: usize, cx: &Context<Workbench>) -> Self {
        Self {
            owner: cx.weak_entity(),
            tree: tree.clone(),
            row,
        }
    }

    fn destinations(&self, wb: &Workbench, indices: &[usize], cx: &App) -> Vec<usize> {
        if wb.checked.read(cx).uses_index(cx) {
            // Both sides of a partially staged file have the same file id.
            // Reject a selection spanning both layers instead of changing it.
            let (target, opposite) = if self.tree.layer(&self.tree.rows[self.row]) == Layer::Staged
            {
                (Layer::Unstaged, Scope::Worktree)
            } else {
                (Layer::Staged, Scope::Index)
            };
            if !wb
                .change_tree
                .targets(&self.tree, None, opposite)
                .is_empty()
            {
                return vec![];
            }
            return self
                .tree
                .groups
                .iter()
                .position(|g| g.layer == target)
                .into_iter()
                .collect();
        }
        let repo = &cx.global::<Settings>().repositories[wb.session.root()];
        let sources = indices
            .iter()
            .map(|&i| &wb.data.status.files[i])
            .filter(|file| file.worktree_status != '?')
            .map(|file| repo.list_for(&file.path))
            .collect::<HashSet<_>>();
        self.tree
            .groups
            .iter()
            .enumerate()
            .filter(|(_, group)| {
                group.layer == Layer::Checked && !sources.contains(&group.list.as_deref())
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub(super) fn start(
        &self,
        _: Point<Pixels>,
        w: &mut Window,
        cx: &mut App,
    ) -> Entity<DragPreview> {
        self.owner
            .update(cx, |workbench, cx| {
                workbench.select_drag_source(&self.tree, self.row, w, cx);
                let indices =
                    workbench
                        .change_tree
                        .targets(&self.tree, Some(self.row), Scope::Commit);
                let destinations = self.destinations(workbench, &indices, cx);
                let window = w.window_handle().window_id();
                let cancel = crate::ui::cancel_drag_on_escape(window, cx);
                let preview = cx.new(|_| DragPreview {
                    source: self.clone(),
                    indices,
                    destinations,
                    scrolling: AutoScroll::default(),
                    window,
                    _cancel: cancel,
                });
                workbench.change_tree.drag = Some(preview.downgrade());
                preview
            })
            .unwrap()
    }
}

impl DragPreview {
    // A drop anywhere in a changelist belongs to its root, never to a
    // particular folder on disk. Keep the hit test and the highlight together.
    fn target(&self, workbench: &Workbench, w: &Window, cx: &App) -> Option<&Group> {
        if !workbench.active || workbench.busy.is_some() {
            return None;
        }
        let cursor = w.mouse_position();
        let scroll = &workbench.changes_scroll.0.borrow().base_handle;
        let bounds = scroll.bounds();
        if !bounds.contains(&cursor) {
            return None;
        }
        let position =
            ((cursor.y - bounds.top() - scroll.offset().y) / px(ROW_HEIGHT)).floor() as usize;
        let tree = &self.source.tree;
        let index = *tree.visible.get(position)?;
        let row = &tree.rows[index];
        if index == self.source.row || !self.destinations.contains(&row.group) {
            return None;
        }
        let group = &tree.groups[row.group];
        let valid_mode = match group.layer {
            Layer::Checked => workbench.can_move_changes(cx) && !prefs(cx).group_by_stage,
            Layer::Staged | Layer::Unstaged => workbench.checked.read(cx).uses_index(cx),
            _ => false,
        };
        valid_mode.then_some(group)
    }
}

impl Render for DragPreview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self
            .source
            .owner
            .upgrade()
            .filter(|_| w.window_handle().window_id() == self.window)
        else {
            return div();
        };
        let wb = owner.read(cx);
        let scroll = wb.changes_scroll.0.borrow().base_handle.clone();
        let bounds = scroll.bounds();
        let cursor = w.mouse_position();
        let delta = if bounds.contains(&cursor) {
            AutoScroll::compute_delta(cursor.y, bounds)
        } else {
            None
        };
        let offset = scroll.offset();
        let max = scroll.max_offset();
        let delta = delta.filter(|dy| (offset.y - *dy).clamp(-max.y, px(0.)) != offset.y);
        self.scrolling.set(delta, cx, |dy, view, cx| {
            let _ = view.source.owner.update(cx, |workbench, cx| {
                let handle = &workbench.changes_scroll.0.borrow().base_handle;
                let offset = handle.offset();
                let y = (offset.y - dy).clamp(-handle.max_offset().y, px(0.));
                handle.set_offset(point(offset.x, y));
                cx.notify();
            });
        });
        let target = self
            .target(owner.read(cx), w, cx)
            .and_then(|group| self.source.tree.visible.binary_search(&group.root).ok())
            .map(|pos| bounds.top() + offset.y + px(ROW_HEIGHT * pos as f32))
            .filter(|&y| y >= bounds.top() && y + px(ROW_HEIGHT) <= bounds.bottom());
        let p = palette(cx);
        let count = super::file_count(self.indices.len(), cx);
        let border = if p.light {
            rgb(0x2675bf)
        } else {
            rgb(0x2f65ca)
        };
        div()
            .when_some(target, |layer, y| {
                layer.child(
                    anchored().position(point(bounds.left(), y)).child(
                        div()
                            .id("changelist-target")
                            .test_support()
                            .w(bounds.size.width)
                            .h(px(ROW_HEIGHT))
                            .bg(border.opacity(if p.light { 0.15 } else { 0.2 }))
                            .border_1()
                            .border_color(border),
                    ),
                )
            })
            .child(
                anchored()
                    .position(cursor)
                    .anchor(Anchor::BottomRight)
                    .child(
                        div()
                            .id("changelist-drag")
                            .test_support()
                            .aria_label(count.clone())
                            .font_family(Region::Sidebar.font(cx))
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .whitespace_nowrap()
                            .text_color(p.ink)
                            .bg(p.paper)
                            .opacity(0.7)
                            .child(count),
                    ),
            )
    }
}

impl Workbench {
    // An index write can trigger another watcher refresh with identical
    // files during the next drag. Only invalidate indices on a real change.
    pub(in crate::workbench) fn cancel_stale_change_drag(
        &mut self,
        next: &WorktreeSnapshot,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .change_tree
            .drag
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some()
            && self.data.status != *next
        {
            self.change_tree.drag = None;
            cx.stop_active_drag(w);
        }
    }

    pub(super) fn can_move_changes(&self, cx: &App) -> bool {
        self.busy.is_none() && !self.checked.read(cx).uses_index(cx)
    }

    pub(super) fn move_change_cursor(
        &mut self,
        event: &DragMoveEvent<ChangeDrag>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.drag(cx).owner != cx.entity() {
            return;
        }
        let allowed = self
            .change_tree
            .drag
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some_and(|drag| drag.read(cx).target(self, w, cx).is_some());
        let cursor = if allowed {
            CursorStyle::Arrow
        } else {
            CursorStyle::OperationNotAllowed
        };
        if cx.active_drag_cursor_style() != Some(cursor) {
            cx.set_active_drag_cursor_style(cursor, w);
        }
    }

    pub(super) fn drop_changes(
        &mut self,
        drag: &ChangeDrag,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if drag.owner != cx.entity() {
            return;
        }
        let Some(preview) = self.change_tree.drag.take().and_then(|drag| drag.upgrade()) else {
            return;
        };
        let preview = preview.read(cx);
        let Some(group) = preview.target(self, w, cx) else {
            return;
        };
        match group.layer {
            Layer::Staged | Layer::Unstaged => {
                let action = if group.layer == Layer::Staged {
                    ChangeAction::Stage
                } else {
                    ChangeAction::Unstage
                };
                let indices = preview.indices.clone();
                self.update_indices(&indices, action, w, cx);
            }
            Layer::Checked => {
                let files = preview
                    .indices
                    .iter()
                    .map(|&i| self.data.status.files[i].clone())
                    .collect();
                self.move_changes(files, group.list.clone(), w, cx);
            }
            _ => {}
        }
    }
}
