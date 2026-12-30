use std::{collections::HashSet, rc::Rc};

use bushlark_core::ChangeAction;
use gpui_kit::{
    assets::IconName as Glyph,
    component::{
        Disableable, Sizable, checkbox::Checkbox, h_flex, menu::ContextMenuExt, scroll::Scrollbar,
        tooltip::Tooltip, v_flex,
    },
    prelude::FluentBuilder,
    *,
};

use super::groups::{DraggedFile, Key, Layer, Tree, has_index, has_worktree};
use crate::settings::{Settings, language, prefs};
use crate::ui::{icon, icons::file_icon, key_label, label, theme::palette, tool};
use crate::workbench::Workbench;

#[derive(Clone, Copy)]
pub(super) enum Scope {
    Commit,
    Worktree,
    Index,
}

impl Scope {
    fn accepts(self, layer: Layer) -> bool {
        match self {
            Self::Commit => layer != Layer::Conflict,
            Self::Worktree => matches!(layer, Layer::Checked | Layer::Unstaged | Layer::Untracked),
            Self::Index => matches!(layer, Layer::Checked | Layer::Staged),
        }
    }
}

#[derive(Default)]
pub(in crate::workbench) struct ChangeTreeState {
    collapsed: HashSet<Key>,
    before_filter: Option<HashSet<Key>>,
    selected: HashSet<Key>,
    lead: Option<Key>,
    anchor: Option<Key>,
    pub(in crate::workbench) preview: Option<EntityId>,
}

impl ChangeTreeState {
    pub(super) fn clear_selection(&mut self) {
        self.selected.clear();
        self.lead = None;
        self.anchor = None;
    }

    fn select(&mut self, tree: &Tree, row: usize, extend: bool, toggle: bool) {
        let key = &tree.rows[row].key;
        if extend
            && let Some(anchor) = self.anchor.as_ref()
            && let Some(start) = tree
                .visible
                .iter()
                .position(|&i| tree.rows[i].key == *anchor)
            && let Some(end) = tree.visible.iter().position(|&i| i == row)
        {
            self.selected = tree.visible[start.min(end)..=start.max(end)]
                .iter()
                .filter(|&&i| i == row || tree.rows[i].key == *anchor || !tree.rows[i].directory())
                .map(|&i| tree.rows[i].key.clone())
                .collect();
        } else {
            if !toggle {
                self.selected.clear();
            }
            if !self.selected.remove(key) {
                self.selected.insert(key.clone());
            }
            self.anchor = Some(key.clone());
        }
        self.lead = self.selected.contains(key).then(|| key.clone());
        if self.lead.is_none() {
            self.anchor = None;
        }
    }

    pub(super) fn targets(&self, tree: &Tree, clicked: Option<usize>, scope: Scope) -> Vec<usize> {
        if let Some(i) = clicked
            && !self.selected.contains(&tree.rows[i].key)
        {
            let row = &tree.rows[i];
            return if scope.accepts(tree.layer(row)) {
                tree.files(row).to_vec()
            } else {
                Vec::new()
            };
        }
        let mut files = Vec::new();
        let mut seen = HashSet::new();
        for &index in &tree.visible {
            let row = &tree.rows[index];
            if scope.accepts(tree.layer(row)) && self.selected.contains(&row.key) {
                files.extend(tree.files(row).iter().copied().filter(|i| seen.insert(*i)));
            }
        }
        files
    }

    pub(super) fn selected(&self, tree: &Tree) -> bool {
        tree.visible
            .iter()
            .any(|&i| self.selected.contains(&tree.rows[i].key))
    }

    fn highlighted(&self, tree: &Tree, mut index: usize) -> bool {
        loop {
            let row = &tree.rows[index];
            if self.selected.contains(&row.key) {
                return true;
            }
            let Some(parent) = row.parent else {
                return false;
            };
            index = parent;
        }
    }
}

impl Workbench {
    pub(in crate::workbench) fn filter_changed(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.change_tree;
        if self.file_filter.read(cx).value().is_empty() {
            if let Some(previous) = state.before_filter.take() {
                state.collapsed = previous;
            }
        } else if state.before_filter.is_none() {
            state.before_filter = Some(std::mem::take(&mut state.collapsed));
        } else {
            state.collapsed.clear();
        }
        state.clear_selection();
        self.selected_file = None;
        self.changes_scroll
            .0
            .borrow()
            .base_handle
            .set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    pub(super) fn change_rows(&self, cx: &App) -> Tree {
        Tree::new(
            &self.data.status.files,
            &cx.global::<Settings>().repositories[self.session.root()],
            prefs(cx),
            self.checked.read(cx).uses_index(cx),
            &self.file_filter.read(cx).value().to_lowercase(),
            language(cx),
            &self.change_tree.collapsed,
        )
    }

    pub(super) fn expand_changes(&mut self, expand: bool, cx: &mut Context<Self>) {
        if expand {
            self.change_tree.collapsed.clear();
        } else {
            let tree = self.change_rows(cx);
            self.change_tree.collapsed.extend(
                tree.rows
                    .iter()
                    .filter(|row| row.directory())
                    .map(|row| row.key.clone()),
            );
            self.change_tree.clear_selection();
            self.selected_file = None;
            self.changes_scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }

    fn toggle_directory(&mut self, tree: &Tree, index: usize, cx: &mut Context<Self>) {
        let row = &tree.rows[index];
        if !self.change_tree.collapsed.remove(&row.key) {
            self.change_tree.collapsed.insert(row.key.clone());
            if let Some(lead) = self.change_tree.lead.as_ref()
                && tree.rows[index + 1..]
                    .iter()
                    .take_while(|r| r.depth > row.depth)
                    .any(|r| &r.key == lead)
            {
                self.change_tree.clear_selection();
                self.selected_file = None;
            }
        }
        cx.notify();
    }

    fn select_change(
        &mut self,
        tree: &Tree,
        index: usize,
        modifiers: Modifiers,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_tree.select(
            tree,
            index,
            modifiers.shift,
            modifiers.platform || modifiers.control,
        );
        self.changes_focus.focus(w, cx);
        let row = &tree.rows[index];
        self.selected_file = None;
        if let Key::File { id, .. } = &row.key
            && self.change_tree.selected.contains(&row.key)
        {
            let file = &self.data.status.files[tree.files(row)[0]];
            self.selected_file = Some(id.clone());
            self.selected_staged = tree.layer(row).shows_index(file);
            if prefs(cx).preview_diff && !file.unmerged && self.change_tree.selected.len() == 1 {
                self.load_change(true, w, cx);
            }
        }
        cx.notify();
    }

    fn mark_rows(&mut self, tree: &Tree, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let row = &tree.rows[index];
        if tree.layer(row) == Layer::Conflict {
            return;
        }
        if self.checked.read(cx).uses_index(cx) {
            let (action, scope) = if tree.layer(row) == Layer::Staged {
                (ChangeAction::Unstage, Scope::Index)
            } else {
                (ChangeAction::Stage, Scope::Worktree)
            };
            let targets = self.change_tree.targets(tree, Some(index), scope);
            self.update_indices(&targets, action, w, cx);
            return;
        }
        let targets = self.change_tree.targets(tree, Some(index), Scope::Commit);
        let files = &self.data.status.files;
        let ids = targets
            .iter()
            .map(|&i| &files[i])
            .filter(|f| !f.unmerged)
            .map(|f| f.id.as_str())
            .collect::<Vec<_>>();
        self.checked.update(cx, |selection, cx| {
            let all = ids.iter().all(|id| selection.includes(id));
            for id in ids {
                if all || !selection.includes(id) {
                    selection.set(id, !all);
                }
            }
            cx.notify();
        });
        cx.notify();
    }

    fn change_keys(
        &mut self,
        tree: &Tree,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.changes_focus.is_focused(w) || tree.visible.is_empty() {
            return;
        }
        let current = tree
            .visible
            .iter()
            .position(|&i| Some(&tree.rows[i].key) == self.change_tree.lead.as_ref());
        if current.is_none()
            && !matches!(event.keystroke.key.as_str(), "up" | "down" | "home" | "end")
        {
            return;
        }
        let position = current.unwrap_or(0);
        let index = tree.visible[position];
        let row = &tree.rows[index];
        let last = tree.visible.len() - 1;
        let target = match event.keystroke.key.as_str() {
            "up" => Some(position.saturating_sub(1)),
            "down" => Some(if current.is_none() {
                0
            } else {
                (position + 1).min(last)
            }),
            "home" => Some(0),
            "end" => Some(last),
            "left" if row.directory() && !self.change_tree.collapsed.contains(&row.key) => {
                self.toggle_directory(tree, index, cx);
                None
            }
            "left" => row
                .parent
                .and_then(|parent| tree.visible.iter().position(|&i| i == parent)),
            "right" if row.directory() && self.change_tree.collapsed.contains(&row.key) => {
                self.toggle_directory(tree, index, cx);
                None
            }
            "right" if row.directory() => (position < last
                && tree.rows[tree.visible[position + 1]].parent == Some(index))
            .then_some(position + 1),
            "enter" => {
                if let Key::File { id, .. } = &row.key {
                    let file = &self.data.status.files[tree.files(row)[0]];
                    self.open_change(id.clone(), tree.layer(row).shows_index(file), w, cx);
                } else {
                    self.toggle_directory(tree, index, cx);
                }
                None
            }
            "space" => {
                self.mark_rows(tree, index, w, cx);
                None
            }
            _ => return,
        };
        if let Some(next) = target {
            self.select_change(tree, tree.visible[next], event.keystroke.modifiers, w, cx);
            self.changes_scroll
                .scroll_to_item(next, ScrollStrategy::Nearest);
        }
        cx.stop_propagation();
    }

    pub(super) fn reveal_change(&mut self, path: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.file_filter
            .update(cx, |filter, cx| filter.set_value("", w, cx));
        self.filter_changed(cx);
        let tree = self.change_rows(cx);
        let Some((index, row)) = tree.rows.iter().enumerate().find(|(_, row)| {
            !row.directory() && self.data.status.files[tree.files(row)[0]].path == path
        }) else {
            return;
        };
        let mut parent = row.parent;
        while let Some(i) = parent {
            self.change_tree.collapsed.remove(&tree.rows[i].key);
            parent = tree.rows[i].parent;
        }
        self.change_tree.select(&tree, index, false, false);
        let file = &self.data.status.files[tree.files(row)[0]];
        self.selected_staged = tree.layer(row).shows_index(file);
        self.selected_file = Some(file.id.clone());
        let tree = self.change_rows(cx);
        if let Some(pos) = tree.visible.iter().position(|&i| i == index) {
            self.changes_scroll
                .scroll_to_item(pos, ScrollStrategy::Center);
        }
        cx.notify();
    }

    fn row_checkbox(&self, tree: &Rc<Tree>, i: usize, cx: &Context<Self>) -> Checkbox {
        let row = &tree.rows[i];
        let files = &self.data.status.files;
        let selection = self.checked.read(cx);
        let targets = tree.files(row);
        let mut partial = false;
        let mut included = 0;
        for &index in targets {
            let file = &files[index];
            if selection.includes(&file.id) {
                included += 1;
                partial |=
                    selection.part(&file.id).is_some() || has_index(file) && has_worktree(file);
            }
        }
        let (id, title): (ElementId, String) = match &row.key {
            Key::Directory { path, .. } if path.is_empty() => (
                SharedString::from(format!("all-{}", row.name)).into(),
                row.name.clone(),
            ),
            Key::Directory { path, .. } => (("include-folder", i).into(), path.clone()),
            Key::File { .. } => {
                let index = targets[0];
                (("include", index).into(), files[index].path.clone())
            }
        };
        let tree = tree.clone();
        Checkbox::new(id)
            .checked(included == targets.len())
            .indeterminate(partial || included > 0 && included < targets.len())
            .accessibility_label(title)
            .on_change(cx.listener(move |this, _, w, cx| {
                cx.stop_propagation();
                this.mark_rows(&tree, i, w, cx);
            }))
    }

    fn tree_row(&self, tree: &Rc<Tree>, position: usize, cx: &Context<Self>) -> AnyElement {
        let i = tree.visible[position];
        let node = &tree.rows[i];
        let group = &tree.groups[node.group];
        let p = palette(cx);
        let tr = language(cx);
        let selected = self.change_tree.highlighted(tree, i);
        let first = position == 0
            || !self
                .change_tree
                .highlighted(tree, tree.visible[position - 1]);
        let last = position + 1 == tree.visible.len()
            || !self
                .change_tree
                .highlighted(tree, tree.visible[position + 1]);
        let staging = self.checked.read(cx).uses_index(cx);
        let directory = node.directory();
        let rows = tree.clone();
        let mut row = h_flex()
            .id(("change-node", i))
            .role(Role::TreeItem)
            .aria_label(node.name.clone())
            .aria_selected(self.change_tree.selected.contains(&node.key))
            .when(directory, |el| {
                el.aria_expanded(!self.change_tree.collapsed.contains(&node.key))
            })
            .group("change-row")
            .gap(px(5.))
            .pl(px(3. + node.depth as f32 * 19.))
            .pr(px(4.))
            .h(px(24.))
            .w_full()
            .cursor_pointer()
            .when_else(
                selected,
                |el| {
                    el.bg(p.accent_light)
                        .when(first, |el| el.rounded_t(px(4.)))
                        .when(last, |el| el.rounded_b(px(4.)))
                },
                |el| el.rounded(px(4.)).hover(|s| s.bg(p.hover)),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                this.select_change(&rows, i, e.modifiers(), w, cx);
                if e.click_count() >= 2 {
                    if let Key::File { id, .. } = &rows.rows[i].key {
                        this.open_change(id.clone(), this.selected_staged, w, cx);
                    } else {
                        this.toggle_directory(&rows, i, cx);
                    }
                }
            }));
        if directory {
            let rows = tree.clone();
            let expanded = !self.change_tree.collapsed.contains(&node.key);
            row = row.child(
                div()
                    .id(("fold-changes", i))
                    .size(px(14.))
                    .flex_shrink_0()
                    .child(
                        icon(if expanded {
                            Glyph::ChevronDown
                        } else {
                            Glyph::ChevronRight
                        })
                        .size(px(14.))
                        .text_color(p.muted),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        cx.stop_propagation();
                        this.changes_focus.focus(w, cx);
                        this.toggle_directory(&rows, i, cx)
                    }))
                    .test_support(),
            );
        } else {
            row = row.child(div().w(px(14.)).flex_shrink_0());
        }
        if !staging && group.layer != Layer::Conflict && !tree.files(node).is_empty() {
            row = row.child(self.row_checkbox(tree, i, cx));
        }
        let owner = cx.weak_entity();
        if directory {
            let count = tree.files(node).len();
            let caption = if count == 1 {
                tr("1 file", "1 个文件").into()
            } else {
                format!("{count} {}", tr("files", "个文件"))
            };
            row = row
                .when(node.depth > 0, |el| {
                    el.child(icon(Glyph::Folder).size(px(15.)).text_color(p.muted))
                })
                .child(
                    label(node.name.clone())
                        .flex_shrink_0()
                        .when(node.depth == 0, |el| el.font_weight(FontWeight::SEMIBOLD)),
                )
                .child(label(caption).text_color(p.muted).flex_shrink_0());
            let list = group.list.clone();
            if group.layer == Layer::Checked {
                let target = list.clone();
                row = row.on_drop(cx.listener(move |this, drag: &DraggedFile, w, cx| {
                    if this.session.id() == drag.session {
                        this.move_file(&drag.path, target.as_deref(), w, cx)
                    }
                }));
                if node.depth == 0
                    && !cx.global::<Settings>().repositories[self.session.root()]
                        .lists
                        .is_empty()
                    && list == cx.global::<Settings>().repositories[self.session.root()].active_list
                {
                    row = row.child(icon(Glyph::Check).size(px(13.)).text_color(p.accent));
                }
            }
            let rows = tree.clone();
            return row
                .test_support()
                .context_menu(move |menu, _, cx| {
                    owner
                        .read_with(cx, |this, cx| {
                            this.selection_menu(menu, &rows, i, &owner, cx)
                        })
                        .unwrap()
                })
                .into_any_element();
        }
        let index = tree.files(node)[0];
        let file = &self.data.status.files[index];
        let staged = group.layer.shows_index(file);
        let status = if staged {
            file.index_status
        } else {
            file.worktree_status
        };
        let color = if file.unmerged {
            p.danger
        } else {
            match status {
                'A' => p.patch_add,
                'D' | '?' => p.patch_remove,
                'R' => p.warn,
                _ => p.accent,
            }
        };
        let path = file.path.clone();
        row = row
            .child(file_icon(&node.name, cx))
            .child(
                label(node.name.clone())
                    .flex_shrink_0()
                    .text_color(color)
                    .id((if staged { "staged-name" } else { "work-name" }, index))
                    .test_support(),
            )
            .tooltip(move |w, cx| Tooltip::new(path.clone()).build(w, cx));
        if prefs(cx).flat_changes
            && let Some((parent, _)) = file.path.rsplit_once('/')
        {
            row = row.child(
                label(parent.to_owned())
                    .text_color(p.muted)
                    .text_ellipsis_start(),
            );
        }
        if self.checked.read(cx).part(&file.id).is_some() || has_index(file) && has_worktree(file) {
            row = row.child(icon(Glyph::ListChecks).size(px(13.)).text_color(p.accent));
        }
        if !file.unmerged {
            let unstage = staged && (staging || !has_worktree(file));
            let id = file.id.clone();
            let (action, glyph, hint) = if unstage {
                (
                    ChangeAction::Unstage,
                    Glyph::Minus,
                    tr("Unstage", "取消暂存"),
                )
            } else {
                (ChangeAction::Stage, Glyph::Plus, tr("Stage", "暂存"))
            };
            row = row.child(div().flex_1()).child(
                div()
                    .when(!staging, |el| {
                        el.invisible().group_hover("change-row", |el| el.visible())
                    })
                    .child(
                        tool(
                            (if unstage { "unstage" } else { "stage" }, index),
                            glyph,
                            hint,
                        )
                        .xsmall()
                        .disabled(self.busy.is_some())
                        .on_click(cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.file_action(action, id.clone(), w, cx);
                        })),
                    ),
            );
        }
        if group.layer == Layer::Checked && file.worktree_status != '?' {
            row = row.on_drag(
                DraggedFile {
                    session: self.session.id().into(),
                    path: file.path.clone(),
                },
                |drag, _, _, cx| cx.new(|_| drag.clone()),
            );
        }
        if self.change_tree.selected.contains(&node.key) && self.change_tree.selected.len() > 1 {
            let rows = tree.clone();
            return row
                .test_support()
                .context_menu(move |menu, _, cx| {
                    owner
                        .read_with(cx, |this, cx| {
                            this.selection_menu(menu, &rows, i, &owner, cx)
                        })
                        .unwrap()
                })
                .into_any_element();
        }
        let id = file.id.clone();
        row.test_support()
            .context_menu(move |menu, _, cx| {
                owner
                    .read_with(cx, |this, cx| {
                        let Some(file) = this.data.status.files.iter().find(|f| f.id == id) else {
                            return menu;
                        };
                        this.file_menu(menu, file, staged, &owner, cx)
                    })
                    .unwrap()
            })
            .into_any_element()
    }

    pub(super) fn tree_view(&self, tree: Rc<Tree>, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let keys = tree.clone();
        let mut list = v_flex()
            .id("change-list")
            .role(Role::Tree)
            .aria_label(tr("Changes", "更改"))
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .px(px(12.))
            .pt(px(3.))
            .pb(px(4.))
            .track_focus(&self.changes_focus)
            .key_context("ChangedFiles")
            .on_key_down(cx.listener(move |this, e, w, cx| this.change_keys(&keys, e, w, cx)));
        if tree.visible.is_empty() {
            let text = if self.refreshing {
                tr("Refreshing…", "正在刷新…")
            } else if !self.data.status.files.is_empty() {
                tr("No matching files", "没有匹配的文件")
            } else {
                tr("No local changes", "没有本地变更")
            };
            return list.child(key_label(text, cx).p_3()).into_any_element();
        }
        let widest = tree
            .visible
            .iter()
            .enumerate()
            .max_by_key(|(_, i)| {
                let row = &tree.rows[**i];
                row.name.chars().count() + row.depth * 2 + if row.directory() { 10 } else { 0 }
            })
            .map(|(i, _)| i);
        let owner = cx.weak_entity();
        let visible = uniform_list("change-rows", tree.visible.len(), move |range, _, cx| {
            owner
                .update(cx, |this, cx| {
                    range
                        .map(|i| this.tree_row(&tree, i, cx))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
        .with_width_from_item(widest)
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .track_scroll(&self.changes_scroll)
        .size_full();
        list = list
            .child(visible)
            .child(Scrollbar::new(&self.changes_scroll).viewport_from_layout());
        list.into_any_element()
    }
}
