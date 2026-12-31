use std::{collections::HashSet, path::PathBuf};

use gpui_kit::{
    assets::IconName as Glyph,
    base::A11yDisabledExt as _,
    component::{h_flex, input::Escape, popover::PopoverState, v_flex},
    prelude::FluentBuilder,
    *,
};

use super::{Filter, FilterPicker};
use crate::{
    settings::{LogAuthor, Settings, language},
    ui::{icon, label, theme::palette},
    workbench::Workbench,
    workspace::Projects,
};

enum Entry {
    Select,
    Tree,
    Author(LogAuthor),
    Root {
        path: PathBuf,
        name: String,
        index: usize,
    },
}

pub(super) struct FilterMenu {
    owner: Entity<Workbench>,
    popup: WeakEntity<PopoverState>,
    filter: Filter,
    focus: FocusHandle,
    entries: Vec<Entry>,
    selected: usize,
    scroll: ScrollHandle,
    hidden: HashSet<PathBuf>,
    picker: Option<Entity<FilterPicker>>,
}

impl FilterMenu {
    pub(super) fn new(
        filter: Filter,
        owner: Entity<Workbench>,
        popup: WeakEntity<PopoverState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let repo = owner.read(cx);
        let mut entries = vec![Entry::Select];
        let mut hidden = HashSet::new();
        if matches!(filter, Filter::User(_)) {
            entries.push(Entry::Author(LogAuthor::Me));
            let recent = &cx.global::<Settings>().repositories[&repo.project_root].recent_authors;
            entries.extend(recent.iter().cloned().map(Entry::Author));
        } else {
            entries.push(Entry::Tree);
            if let Some(project) = Projects::for_window(window, cx)
                && project.roots.len() > 1
            {
                if repo.combined_log(cx).is_some() {
                    hidden.clone_from(&project.hidden_roots);
                }
                for (index, view) in project.roots.iter().enumerate() {
                    let root = view.read(cx);
                    entries.push(Entry::Root {
                        path: root.session.root().to_owned(),
                        name: root.root_label(),
                        index,
                    });
                }
            }
        }
        let focus = cx.focus_handle();
        let target = focus.clone();
        window.defer(cx, move |w, cx| target.focus(w, cx));
        Self {
            owner,
            popup,
            filter,
            focus,
            entries,
            selected: 0,
            scroll: ScrollHandle::new(),
            hidden,
            picker: None,
        }
    }

    fn close(&self, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self.popup.update(cx, |menu, cx| menu.dismiss(w, cx));
    }

    fn last_visible_root(&self, path: &std::path::Path) -> bool {
        // The two path selection commands precede the repository checkboxes.
        let roots = self.entries.len() - 2;
        !self.hidden.contains(path) && self.hidden.len() + 1 == roots
    }

    fn activate(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        match &self.entries[index] {
            entry @ (Entry::Select | Entry::Tree) => {
                self.picker = Some(cx.new(|cx| {
                    FilterPicker::new(
                        self.filter.clone(),
                        matches!(entry, Entry::Tree),
                        self.owner.clone(),
                        self.popup.clone(),
                        w,
                        cx,
                    )
                }));
            }
            Entry::Author(author) => {
                let filter = Filter::User(Some(author.clone()));
                self.close(w, cx);
                self.owner
                    .update(cx, |repo, cx| repo.apply_log_filter(filter, w, cx));
            }
            Entry::Root { path, .. } => {
                if self.last_visible_root(path) {
                    return;
                }
                if !self.hidden.remove(path) {
                    self.hidden.insert(path.clone());
                }
                let hidden = self.hidden.clone();
                self.owner
                    .update(cx, |repo, cx| repo.set_log_roots(hidden, w, cx));
            }
        }
        cx.notify();
    }

    fn key_down(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let count = self.entries.len();
        match e.keystroke.key.as_str() {
            "up" => self.selected = (self.selected + count - 1) % count,
            "down" => self.selected = (self.selected + 1) % count,
            "enter" | "space" => self.activate(self.selected, w, cx),
            "escape" => self.close(w, cx),
            "backspace" | "delete" => {
                let clear = if matches!(self.filter, Filter::User(_)) {
                    Filter::User(None)
                } else {
                    Filter::Paths(None)
                };
                self.close(w, cx);
                self.owner
                    .update(cx, |repo, cx| repo.apply_log_filter(clear, w, cx));
            }
            _ => return,
        }
        self.scroll.scroll_to_item(self.selected);
        cx.stop_propagation();
        cx.notify();
    }

    fn row(&self, i: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let tr = language(cx);
        let p = palette(cx);
        let user = matches!(self.filter, Filter::User(_));
        let marked = matches!(self.entries.last(), Some(Entry::Root { .. }));
        let (id, title): (ElementId, &str) = match &self.entries[i] {
            Entry::Select => (
                (if user { "select-user" } else { "select-path" }).into(),
                tr("Select…", "选择…"),
            ),
            Entry::Tree => (
                "select-path-tree".into(),
                tr("Select in Tree…", "在目录树中选择…"),
            ),
            Entry::Author(author) if i == 1 => ("user-me".into(), author.title(tr)),
            Entry::Author(author) => (("recent-user", i - 2).into(), author.title(tr)),
            Entry::Root { name, index, .. } => (("filter-root", *index).into(), name),
        };
        let disabled =
            matches!(&self.entries[i], Entry::Root {path,..} if self.last_visible_root(path));
        let mut row = h_flex()
            .id(id)
            .role(Role::MenuItem)
            .aria_label(title.to_owned())
            .h(px(24.))
            .px(px(8.))
            .gap(px(4.))
            .w_full()
            .flex_shrink_0()
            .rounded(px(4.))
            .cursor_pointer()
            .when(self.selected == i, |row| {
                row.bg(p.menu_selection()).text_color(p.selection_ink())
            })
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.selected != i {
                    this.selected = i;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, w, cx| this.activate(i, w, cx)));
        if let Entry::Root { path, index, .. } = &self.entries[i] {
            let checked = !self.hidden.contains(path);
            let color = Workbench::root_color(*index, cx);
            row = row
                .aria_selected(checked)
                .when(disabled, |el| el.cursor_default().opacity(0.64))
                .child(
                    h_flex()
                        .size(px(14.))
                        .flex_shrink_0()
                        .rounded(px(2.))
                        .border_1()
                        .border_color(color)
                        .justify_center()
                        .when(checked, |marker| {
                            marker
                                .bg(color.opacity(0.72))
                                .child(icon(Glyph::Check).size(px(13.)).text_color(p.ink))
                        }),
                );
        } else if marked {
            row = row.pl(px(26.));
        }
        row.child(label(title.to_owned()).flex_1().text_ellipsis_start())
            .test_support()
            .a11y_disabled(disabled)
    }
}

impl Render for FilterMenu {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(picker) = &self.picker {
            return picker.clone().into_any_element();
        }
        let p = palette(cx);
        let tr = language(cx);
        let mut list = v_flex()
            .id("filter-options")
            .w_full()
            .max_h((w.viewport_size().height - px(210.)).min(px(330.)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for i in 0..self.entries.len() {
            let mut item = v_flex().w_full().flex_shrink_0();
            if i == 2 {
                let title = if matches!(self.filter, Filter::User(_)) {
                    tr("Recent", "最近使用")
                } else {
                    tr("Roots", "仓库")
                };
                item = item.child(div().h_px().mt(px(4.)).bg(p.line)).child(
                    label(title)
                        .pl(px(8.))
                        .text_size(px(12.))
                        .line_height(px(25.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.muted),
                );
            }
            list = list.child(item.child(self.row(i, cx)));
        }
        v_flex()
            .id("history-filter-menu")
            .role(Role::Menu)
            .track_focus(&self.focus)
            .w(px(210.))
            .p(px(7.))
            .rounded(px(9.))
            .bg(p.surface.blend(p.ink.opacity(0.09)))
            .text_color(p.ink)
            .text_size(px(13.))
            .border_1()
            .border_color(p.ink.opacity(0.26))
            .shadow_lg()
            .child(list)
            .child(
                div()
                    .pl(px(12.))
                    .mt(px(12.))
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(p.muted)
                    .child(tr("Press ⌫ to clear the filter", "按 ⌫ 清除筛选")),
            )
            .on_key_down(cx.listener(Self::key_down))
            .capture_action(cx.listener(|this, _: &Escape, w, cx| {
                this.close(w, cx);
                cx.stop_propagation();
            }))
            .test_support()
            .into_any_element()
    }
}
