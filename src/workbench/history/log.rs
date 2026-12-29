use bushlark_core::{HistoryFilters, HistoryRefKind, HistoryRow};
use gpui_kit::component::{
    Selectable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    notification::Notification,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{day_string, graph, parse_day};
use crate::settings::{Settings, language, prefs, save_settings};
use crate::ui::{
    copy_text,
    form::Form,
    icon, key_label, label, menu_item, short_oid,
    theme::{Region, palette},
    timestamp, tool,
};
use crate::workbench::Workbench;

impl Workbench {
    pub(in crate::workbench) fn load_log(
        &mut self,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.log.loading {
            self.log.restart |= !next;
            return;
        }
        if self.busy.is_some() {
            return;
        }
        if self.data.status.head.oid().is_none() && self.log.scope.is_none() {
            self.log.page = None;
            self.log.selected = None;
            self.log.details = None;
            self.log.error = None;
            cx.notify();
            return;
        }
        let history = if next {
            let Some(page) = &self.log.page else { return };
            if page.exhausted || self.log.error.is_some() {
                return;
            }
            Some(page.history_id.clone())
        } else {
            None
        };
        let previous = self.log.selected_oid();
        let scope = self.log.scope.clone();
        let mut filters = self.log.filters.clone();
        if self.log.bookmarks_only {
            filters.only_oids = Some(
                cx.global::<Settings>().repositories[self.session.root()]
                    .bookmarks
                    .iter()
                    .cloned()
                    .collect(),
            );
        }
        self.log.loading = true;
        self.log.error = None;
        let session = self.session.clone();
        let epoch = self.epoch;
        let task = cx.background_executor().spawn(async move {
            if next {
                session.read_history_page(history.as_deref(), None)
            } else {
                session.read_history_page_with_filters(None, scope.as_deref(), Some(&filters))
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.log.loading = false;
                if std::mem::take(&mut this.log.restart) || this.epoch != epoch {
                    this.load_log(false, window, cx);
                    return;
                }
                match result {
                    Ok(page) if next => {
                        if let Some(old) = this
                            .log
                            .page
                            .as_mut()
                            .filter(|old| old.history_id == page.history_id)
                        {
                            old.rows.extend(page.rows);
                            old.exhausted = page.exhausted;
                        }
                    }
                    Ok(page) => {
                        let selected = previous
                            .and_then(|id| page.rows.iter().position(|row| row.oid == id))
                            .unwrap_or(0);
                        this.log.page = Some(page);
                        this.log.selected = None;
                        this.log.compare = None;
                        this.log.details = None;
                        this.log.identity = None;
                        this.log.file = None;
                        this.select_commit(selected, false, window, cx);
                    }
                    Err(error) => {
                        if !next {
                            this.log.page = None;
                            this.log.details = None;
                            this.log.selected = None;
                        }
                        this.log.error = Some(error.message.clone());
                        this.report(error, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn select_commit(
        &mut self,
        index: usize,
        compare: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self.log.page.as_ref() else {
            return;
        };
        let Some(row) = page.rows.get(index) else {
            return;
        };
        let id = page.history_id.clone();
        let oid = row.oid.clone();
        if compare {
            self.log.compare = self.log.selected_oid().filter(|old| *old != oid);
        } else {
            self.log.compare = None;
        }
        self.log.selected = Some(index);
        self.log.details = None;
        self.log.identity = None;
        self.log.file = None;
        self.log.collapsed.clear();
        self.log.signature = None;
        self.log.files_scroll = UniformListScrollHandle::new();
        self.log
            .scroll
            .scroll_to_item(index, ScrollStrategy::Nearest);
        let current = id.clone();
        let selected = oid.clone();
        self.query(
            window,
            cx,
            move |session| {
                let details = session.read_commit_details(&id, &oid)?;
                let identity = session.commit_identity(&oid)?;
                Ok((details, identity))
            },
            move |this, (details, identity), _, _| {
                if this
                    .log
                    .page
                    .as_ref()
                    .is_some_and(|page| page.history_id == current)
                    && this.log.current().is_some_and(|row| row.oid == selected)
                {
                    this.log.identity = Some(identity);
                    this.log.details = Some(details);
                }
            },
        );
        cx.notify();
    }

    pub(in crate::workbench) fn navigate_to(
        &mut self,
        oid: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_log(window, cx);
        if let Some(index) = self.log.rows().iter().position(|row| row.oid == oid) {
            self.select_commit(index, false, window, cx);
        } else {
            self.log.filters = HistoryFilters::default();
            self.log
                .search
                .update(cx, |field, cx| field.set_value("", window, cx));
            self.select_scope(Some(format!("revision:{oid}")), false, window, cx);
        }
    }

    pub(in crate::workbench) fn select_scope(
        &mut self,
        scope: Option<String>,
        all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.log.scope = scope;
        self.log.filters.all_branches = all;
        if all {
            self.log.filters.lines = None;
        }
        self.log.selected = None;
        self.log.bookmarks_only = false;
        self.show_log(window, cx);
        self.load_log(false, window, cx);
    }

    pub(in crate::workbench) fn search_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.log.search.read(cx).value().trim().to_owned();
        let hash =
            value.len() >= 4 && value.len() <= 64 && value.bytes().all(|c| c.is_ascii_hexdigit());
        if hash {
            let revision = value.clone();
            self.query(
                window,
                cx,
                move |session| session.resolve_commit(&revision),
                |this, oid, w, cx| this.navigate_to(oid, w, cx),
            );
            return;
        }
        self.log.filters.text = value;
        self.log.selected = None;
        self.load_log(false, window, cx);
    }

    fn reset_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.log
            .search
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.log.filters = HistoryFilters::default();
        self.log.bookmarks_only = false;
        self.log.scope = None;
        self.log.selected = None;
        self.load_log(false, window, cx);
    }

    fn filter_form(&self, window: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let f = &self.log.filters;
        let owner = cx.weak_entity();
        Form::new(tr("Filter Commits", "筛选提交"), tr("Apply", "应用"))
            .field(tr("Author", "作者"), f.author.clone().unwrap_or_default())
            .field(
                tr("Since (YYYY-MM-DD)", "开始日期 (YYYY-MM-DD)"),
                day_string(f.since),
            )
            .field(
                tr("Until (YYYY-MM-DD)", "结束日期 (YYYY-MM-DD)"),
                day_string(f.until),
            )
            .field(
                tr("Path relative to repository", "仓库内路径"),
                f.path.clone().unwrap_or_default(),
            )
            .check(tr("Match case", "区分大小写"), f.match_case)
            .check(tr("Regular expression", "正则表达式"), f.regex)
            .open(window, cx, move |values, w, cx| {
                let field =
                    |i: usize| (!values.fields[i].is_empty()).then(|| values.fields[i].clone());
                let since = parse_day(&values.fields[1], false);
                let until = parse_day(&values.fields[2], true);
                if field(1).is_some() != since.is_some()
                    || field(2).is_some() != until.is_some()
                    || since.zip(until).is_some_and(|(a, b)| a > b)
                {
                    w.push_notification(
                        Notification::warning(tr(
                            "Enter a valid date range.",
                            "请输入有效的日期范围。",
                        )),
                        cx,
                    );
                    return false;
                }
                let _ = owner.update(cx, |this, cx| {
                    let filters = &mut this.log.filters;
                    filters.author = field(0);
                    filters.path = field(3);
                    filters.lines = None;
                    filters.follow = false;
                    filters.since = since;
                    filters.until = until;
                    filters.match_case = values.checks[0];
                    filters.regex = values.checks[1];
                    this.search_log(w, cx);
                });
                true
            });
    }

    pub(in crate::workbench) fn scope_name(&self, cx: &App) -> String {
        if self.log.filters.all_branches {
            return language(cx)("All branches", "全部分支").into();
        }
        match self.log.scope.as_deref() {
            Some(id) if id.starts_with("revision:") => short_oid(&id[9..]).into(),
            Some(id) => self
                .data
                .references
                .iter()
                .find(|item| item.id == id)
                .map(|item| item.name.clone())
                .unwrap_or_else(|| id.into()),
            None => "HEAD".into(),
        }
    }

    pub(in crate::workbench) fn scope_menu(
        &self,
        mut menu: PopupMenu,
        cx: &App,
        owner: WeakEntity<Self>,
    ) -> PopupMenu {
        let tr = language(cx);
        menu = menu
            .max_h(px(440.))
            .scrollable(true)
            .item(
                menu_item(&owner, "HEAD", |this, w, cx| {
                    this.select_scope(None, false, w, cx)
                })
                .checked(self.log.scope.is_none() && !self.log.filters.all_branches),
            )
            .item(
                menu_item(&owner, tr("All branches", "全部分支"), |this, w, cx| {
                    this.select_scope(None, true, w, cx)
                })
                .checked(self.log.filters.all_branches),
            );
        for reference in &self.data.references {
            let id = reference.id.clone();
            let glyph = match reference.kind {
                HistoryRefKind::Tag => Glyph::Tag,
                HistoryRefKind::Remote => Glyph::Cloud,
                HistoryRefKind::Local => Glyph::GitBranch,
            };
            menu = menu.item(
                menu_item(&owner, reference.name.clone(), move |this, w, cx| {
                    this.select_scope(Some(id.clone()), false, w, cx)
                })
                .icon(icon(glyph))
                .checked(self.log.scope.as_deref() == Some(&reference.id)),
            );
        }
        menu
    }

    fn log_toolbar(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let owner = cx.weak_entity();
        let scope = Button::new("history-scope")
            .ghost()
            .small()
            .icon(icon(Glyph::GitBranch))
            .child(label(self.scope_name(cx)).max_w(px(120.)))
            .dropdown_menu(move |menu, _, cx| {
                owner
                    .read_with(cx, |this, cx| this.scope_menu(menu, cx, owner.clone()))
                    .unwrap()
            });
        let f = &self.log.filters;
        let owner = cx.weak_entity();
        let options = [
            (tr("First parent only", "仅第一父提交"), f.first_parent),
            (tr("Hide merge commits", "隐藏合并提交"), f.hide_merges),
            (tr("Date order", "按日期排序"), f.date_order),
            (tr("Bookmarks only", "仅显示书签"), self.log.bookmarks_only),
        ];
        let sort = tool(
            "graph-options",
            Glyph::ArrowDownWideNarrow,
            tr("Graph options", "图形选项"),
        )
        .dropdown_menu(move |mut menu, _, _| {
            for (i, (title, on)) in options.iter().copied().enumerate() {
                menu = menu.item(
                    menu_item(&owner, title, move |this, w, cx| {
                        let f = &mut this.log.filters;
                        match i {
                            0 => f.first_parent = !on,
                            1 => f.hide_merges = !on,
                            2 => f.date_order = !on,
                            _ => this.log.bookmarks_only = !on,
                        }
                        this.load_log(false, w, cx);
                    })
                    .checked(on),
                );
            }
            menu
        });
        h_flex()
            .h(px(36.))
            .w_full()
            .gap_1()
            .px_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(p.line)
            .child(
                div().flex_1().min_w(px(72.)).max_w(px(320.)).child(
                    Input::new(&self.log.search)
                        .id("log-search")
                        .small()
                        .prefix(icon(Glyph::Search))
                        .cleanable(true)
                        .aria_label(tr("Text or hash", "提交信息或哈希")),
                ),
            )
            .child(scope)
            .child(
                tool(
                    "filters",
                    Glyph::ListFilter,
                    tr("Author, date or path", "作者、日期或路径"),
                )
                .selected(self.log.filter_active())
                .on_click(cx.listener(|this, _, w, cx| this.filter_form(w, cx))),
            )
            .when(self.log.filter_active() || self.log.scope.is_some(), |el| {
                el.child(
                    tool("clear-filters", Glyph::X, tr("Clear filters", "清除筛选"))
                        .on_click(cx.listener(|this, _, w, cx| this.reset_filters(w, cx))),
                )
            })
            .child(sort)
            .when_some(
                self.file_rewrite
                    .as_ref()
                    .filter(|split| split.matches(&self.data.status.head)),
                |bar, edit| {
                    let title = if edit.extracted_oid().is_some() {
                        tr("Undo Commit Split…", "撤销拆分提交…")
                    } else {
                        tr("Undo Removal…", "撤销移除更改…")
                    };
                    bar.child(
                        tool("undo-file-rewrite", Glyph::Undo2, title)
                            .on_click(cx.listener(|this, _, w, cx| this.undo_file_rewrite(w, cx))),
                    )
                },
            )
            .child(div().flex_1())
            .child(
                tool(
                    "inspect",
                    Glyph::PanelRight,
                    tr("Commit details", "提交详情"),
                )
                .selected(
                    self.inspector && (!self.sidebar || window.viewport_size().width >= px(995.)),
                )
                .on_click(cx.listener(|this, _, w, cx| {
                    if w.viewport_size().width < px(995.) && this.sidebar {
                        this.sidebar = false;
                        this.inspector = true;
                    } else {
                        this.inspector = !this.inspector;
                    }
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    pub(in crate::workbench) fn toggle_bookmark(
        &mut self,
        oid: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let marks = &mut cx
            .global_mut::<Settings>()
            .repositories
            .get_mut(self.session.root())
            .unwrap()
            .bookmarks;
        if !marks.remove(oid) {
            marks.insert(oid.into());
        }
        save_settings(window, cx);
        if self.log.bookmarks_only {
            self.load_log(false, window, cx);
        }
        cx.notify();
    }

    fn history_row(
        &self,
        index: usize,
        row: &HistoryRow,
        width: Pixels,
        cx: &Context<Self>,
    ) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        let options = prefs(cx);
        let head = self.data.status.head.oid() == Some(&row.oid);
        let selected =
            self.log.selected == Some(index) || self.log.compare.as_ref() == Some(&row.oid);
        let marks = &cx.global::<Settings>().repositories[self.session.root()].bookmarks;
        let marked = marks.contains(&row.oid);
        let author = row.author_name.clone();
        let hash = short_oid(&row.oid).to_owned();
        let owner = cx.weak_entity();
        let oid = row.oid.clone();
        let date = timestamp(row.committed_at);
        let details = self.inspector && (!self.sidebar || width >= px(995.));
        let row_width = f32::from(width)
            - 48.
            - if self.sidebar { 280. } else { 0. }
            - if details { 295. } else { 0. };
        let mut content = h_flex()
            .id(("commit", index))
            .h(px(26.))
            .w_full()
            .gap_1()
            .pr_2()
            .cursor_pointer()
            .rounded(px(4.))
            .overflow_hidden()
            .when_else(
                selected,
                |el| el.bg(p.accent_light),
                |el| el.hover(|el| el.bg(p.hover)),
            )
            .child(graph(row, head, cx));
        if let Some(badges) = self.log.badges.get(&row.oid) {
            for badge in badges.iter().take(if row_width > 730. { 2 } else { 1 }) {
                let color = if head { p.lanes[2] } else { p.accent };
                content = content.child(
                    label(badge.clone())
                        .text_size(px(11.))
                        .max_w(px(120.))
                        .text_color(color)
                        .px(px(5.))
                        .bg(color.opacity(0.14))
                        .rounded(px(4.)),
                );
            }
        }
        content
            .when(marked, |el| {
                el.child(icon(Glyph::Bookmark).text_color(p.warn))
            })
            .child(
                label(row.summary.clone())
                    .flex_1()
                    .when(row.parent_oids.len() > 1 && !selected, |el| {
                        el.text_color(p.muted)
                    })
                    .id(("summary", index))
                    .test_support(),
            )
            .when(!options.hide_author && row_width >= 395., |el| {
                el.child(
                    label(author)
                        .w(px(if row_width >= 690. { 115. } else { 86. }))
                        .text_size(px(12.)),
                )
            })
            .when(!options.hide_date && row_width >= 510., |el| {
                el.child(key_label(date, cx).w(px(117.)))
            })
            .when(!options.hide_hash && row_width >= 700., |el| {
                el.child(key_label(hash, cx).font_family("JetBrains Mono").w(px(65.)))
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                this.log.focus.focus(w, cx);
                this.select_commit(
                    index,
                    event.modifiers().platform || event.modifiers().shift,
                    w,
                    cx,
                );
                if event.click_count() == 2
                    && let Some(oid) = this.log.selected_oid()
                {
                    this.open_commit_patch(oid, w, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, w, cx| {
                    if this.log.selected != Some(index) {
                        this.select_commit(index, false, w, cx)
                    }
                }),
            )
            .context_menu(move |menu, _, cx| {
                let owner = owner.clone();
                let oid = oid.clone();
                let copy = oid.clone();
                let bookmark = oid.clone();
                let menu = menu
                    .item(
                        PopupMenuItem::new(tr("Copy Revision", "复制提交哈希"))
                            .icon(icon(Glyph::Copy))
                            .on_click(move |_, _, cx| copy_text(copy.clone(), cx)),
                    )
                    .item(
                        menu_item(
                            &owner,
                            tr("Toggle Bookmark", "切换书签"),
                            move |this, w, cx| this.toggle_bookmark(&bookmark, w, cx),
                        )
                        .checked(marked),
                    );
                owner
                    .read_with(cx, |this, cx| this.commit_menu(menu, oid, &owner, cx))
                    .unwrap()
            })
            .into_any_element()
    }

    fn log_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.log.focus.is_focused(window) {
            return;
        }
        let current = self.log.selected.unwrap_or(0);
        let count = self.log.rows().len();
        let index = match event.keystroke.key.as_str() {
            "up" => current.saturating_sub(1),
            "down" => current + 1,
            "home" => 0,
            "end" => count.saturating_sub(1),
            "pageup" => current.saturating_sub(15),
            "pagedown" => (current + 15).min(count.saturating_sub(1)),
            "left" | "right" => {
                let Some(row) = self.log.current() else {
                    return;
                };
                let adjacent = if event.keystroke.key == "right" {
                    row.parent_oids
                        .first()
                        .and_then(|id| self.log.rows().iter().position(|r| r.oid == *id))
                } else {
                    self.log
                        .rows()
                        .iter()
                        .rposition(|r| r.parent_oids.contains(&row.oid))
                };
                let Some(index) = adjacent else {
                    return;
                };
                index
            }
            "enter" => {
                if let Some(oid) = self.log.selected_oid() {
                    self.open_commit_patch(oid, window, cx);
                }
                return;
            }
            "f3" | "f11" => {
                if let Some(oid) = self.log.selected_oid() {
                    self.toggle_bookmark(&oid, window, cx);
                }
                return;
            }
            _ => return,
        };
        self.select_commit(index, event.keystroke.modifiers.shift, window, cx);
        cx.stop_propagation();
    }

    pub(in crate::workbench) fn log_view(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        let owner = cx.weak_entity();
        let rows = self.log.rows();
        let count = rows.len();
        let mut view = v_flex()
            .size_full()
            .bg(p.surface)
            .min_h_0()
            .font_family(Region::History.font(cx))
            .child(self.log_toolbar(window, cx));
        if let Some(path) = &self.log.filters.path {
            view = view.child(
                key_label(
                    self.log
                        .filters
                        .lines
                        .map(|(a, b)| format!("{path}  L{a}–{b}"))
                        .unwrap_or_else(|| path.clone()),
                    cx,
                )
                .px_3()
                .py_1()
                .bg(p.paper)
                .w_full(),
            );
        }
        if count == 0 {
            let text = if let Some(error) = self.log.error.as_deref() {
                error.to_owned()
            } else if self.refreshing || self.log.loading {
                tr("Loading…", "正在读取…").into()
            } else if self.data.status.head.oid().is_none() {
                tr("No commits yet", "还没有提交").into()
            } else {
                tr("No matching commits", "没有匹配的提交").into()
            };
            view = view.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .text_color(p.muted)
                    .child(text),
            );
        } else {
            let list = uniform_list("git-log", count, move |range, window, cx| {
                owner
                    .update(cx, |this, cx| {
                        if range.end + 20 >= count && !this.log.loading {
                            this.load_log(true, window, cx);
                        }
                        let width = window.viewport_size().width;
                        range
                            .filter_map(|i| {
                                this.log
                                    .rows()
                                    .get(i)
                                    .map(|row| this.history_row(i, row, width, cx))
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            })
            .track_scroll(&self.log.scroll)
            .size_full();
            view = view.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p_1()
                    .track_focus(&self.log.focus)
                    .key_context("GitLog")
                    .on_key_down(cx.listener(Self::log_key))
                    .child(list),
            );
        }
        view.into_any_element()
    }
}
