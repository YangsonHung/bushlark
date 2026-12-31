use bushlark_core::{HistoryFilters, HistoryRow, IntegrationAction};
use gpui_kit::component::{
    Disableable, Selectable, Sizable, h_flex,
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{ProjectLog, draw_graph, last_lane};
use crate::settings::{Preferences, Settings, language, prefs, save_settings};
use crate::ui::{
    copy_text,
    form::Form,
    icon, key_label, label, menu_item, short_oid,
    theme::{Region, palette},
    tool,
};
use crate::workbench::{Workbench, WorkbenchEvent};
use crate::workspace::Projects;

fn log_date(seconds: i64, cx: &App) -> String {
    let Some(time) = chrono::DateTime::from_timestamp(seconds, 0) else {
        return String::new();
    };
    let time = time.with_timezone(&chrono::Local);
    let tr = language(cx);
    let days = chrono::Local::now().date_naive() - time.date_naive();
    match days.num_days() {
        0 => format!("{} {}", tr("Today", "今天"), time.format("%H:%M")),
        1 => format!("{} {}", tr("Yesterday", "昨天"), time.format("%H:%M")),
        _ => time.format("%Y-%m-%d %H:%M").to_string(),
    }
}

impl Workbench {
    pub(in crate::workbench) fn load_log(
        &mut self,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !next && self.active {
            self.sync_log_filters(window, cx);
        }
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
            cx.emit(WorkbenchEvent::HistoryChanged);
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
        let restore_index = self.log.restore_selection.as_ref().map(|(index, _)| *index);
        let scope = self.log.scope.clone();
        let mut filters = self.log.filters.clone();
        if self.log.bookmarks_only {
            filters.only_oids = Some(
                cx.global::<Settings>().repositories[self.session.root()]
                    .project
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
            if let Some(id) = history {
                return session.read_history_page(Some(&id), None);
            }
            let mut page =
                session.read_history_page_with_filters(None, scope.as_deref(), Some(&filters))?;
            if let Some(index) = restore_index {
                while !page.exhausted && page.rows.len() <= index {
                    let more = session.read_history_page(Some(&page.history_id), None)?;
                    page.rows.extend(more.rows);
                    page.exhausted = more.exhausted;
                }
            }
            Ok(page)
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
                            this.log.last_lane = this.log.last_lane.max(last_lane(&page.rows));
                            old.rows.extend(page.rows);
                            old.exhausted = page.exhausted;
                        }
                    }
                    Ok(page) => {
                        let selected = match this.log.restore_selection.take() {
                            Some((_, oid)) => page.rows.iter().position(|row| row.oid == oid),
                            None => this
                                .log
                                .selected_oid()
                                .and_then(|id| page.rows.iter().position(|row| row.oid == id))
                                .or(Some(0)),
                        };
                        this.log.last_lane = last_lane(&page.rows);
                        this.log.page = Some(page);
                        this.log.selected = None;
                        this.log.compare = None;
                        this.log.details = None;
                        this.log.identity = None;
                        this.log.file = None;
                        if let Some(index) = selected
                            && !this
                                .hidden_roots(cx)
                                .is_some_and(|hidden| hidden.contains(this.session.root()))
                        {
                            this.select_commit(index, false, window, cx);
                        }
                    }
                    Err(error) => {
                        if !next {
                            this.log.restore_selection = None;
                            this.log.page = None;
                            this.log.details = None;
                            this.log.selected = None;
                        }
                        this.log.error = Some(error.message.clone());
                        this.report(error, window, cx);
                    }
                }
                cx.emit(WorkbenchEvent::HistoryChanged);
                if restore_index.is_some() {
                    // Wait until the workspace has merged the restored page.
                    cx.defer_in(window, |this, _, cx| this.reveal_project_commit(cx));
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn select_commit(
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
        self.query(
            window,
            cx,
            move |session| {
                let details = match session.read_commit_details(&id, &oid) {
                    Err(error) if error.code == "stale_history" => return Ok(None),
                    result => result?,
                };
                let identity = session.commit_identity(&oid)?;
                Ok(Some((details, identity)))
            },
            |this, result, _, _| {
                let Some((details, identity)) = result else {
                    return;
                };
                if this
                    .log
                    .page
                    .as_ref()
                    .is_some_and(|page| page.history_id == details.history_id)
                    && this.log.current().is_some_and(|row| row.oid == details.oid)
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
            self.reveal_project_commit(cx);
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
        self.project_log = false;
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
            return self.go_to_revision(value, window, cx);
        }
        self.log.filters.text = value;
        self.log.selected = None;
        self.load_log(false, window, cx);
    }

    pub(in crate::workbench) fn go_to_form(&self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        let tr = language(cx);
        Form::new(
            tr("Go to Hash or Branch…", "跳转到提交或分支…"),
            tr("Go to", "跳转"),
        )
        .field(tr("Hash, branch or tag", "哈希、分支或标签"), "")
        .open(w, cx, move |answers, w, cx| {
            let name = answers.fields[0].trim();
            if name.is_empty() {
                return false;
            }
            let _ = owner.update(cx, |this, cx| {
                this.go_to_revision(name.to_owned(), w, cx);
            });
            true
        });
    }

    fn go_to_revision(&self, revision: String, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_log;
        self.query(
            window,
            cx,
            move |session| session.resolve_commit(&revision),
            move |this, oid, w, cx| {
                if tab == this.active_log {
                    this.navigate_to(oid, w, cx);
                }
            },
        );
    }

    pub(super) fn reset_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.log
            .search
            .update(cx, |field, cx| field.set_value("", window, cx));
        if self
            .hidden_roots(cx)
            .is_some_and(|hidden| !hidden.is_empty())
        {
            self.set_log_roots(Default::default(), window, cx);
        }
        self.log.filters = HistoryFilters::default();
        self.log.bookmarks_only = false;
        self.log.scope = None;
        self.log.selected = None;
        self.load_log(false, window, cx);
    }

    pub(in crate::workbench) fn scope_name(&self, cx: &Context<Self>) -> String {
        if self.combined_log(cx).is_some() {
            return self
                .root_filter_label(cx)
                .unwrap_or_else(|| language(cx)("All Repositories", "全部仓库").into());
        }
        self.log_title(self.log.scope.as_deref(), self.log.filters.all_branches, cx)
    }

    pub(in crate::workbench) fn log_title(
        &self,
        scope: Option<&str>,
        all: bool,
        cx: &App,
    ) -> String {
        if all {
            return language(cx)("All branches", "全部分支").into();
        }
        match scope {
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

    fn log_toolbar(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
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
        .with_size(px(20.))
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
        let owner = cx.weak_entity();
        let details = self.details_visible(window);
        let branches = self.branches_visible(window);
        let display = prefs(cx);
        type SetHidden = fn(&mut Preferences, bool);
        let columns: [(_, _, SetHidden); 3] = [
            (
                tr("Show author", "显示作者"),
                display.hide_author,
                |p, v| p.hide_author = v,
            ),
            (
                tr("Show date", "显示日期"),
                display.hide_date,
                |p, v| p.hide_date = v,
            ),
            (
                tr("Show hash", "显示提交哈希"),
                display.hide_hash,
                |p, v| p.hide_hash = v,
            ),
        ];
        let view = tool("log-options", Glyph::Eye, tr("View options", "视图选项"))
            .with_size(px(20.))
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu
                    .item(
                        menu_item(
                            &owner,
                            tr("Show branches", "显示分支"),
                            |this, w, cx| this.toggle_branches(w, cx),
                        )
                        .checked(branches),
                    )
                    .item(
                        menu_item(&owner, tr("Show details", "显示详情"), |this, w, cx| {
                            this.toggle_details(w, cx);
                        })
                        .checked(details),
                    )
                    .separator();
                for (title, hidden, set_hidden) in columns {
                    menu = menu.item(PopupMenuItem::new(title).checked(!hidden).on_click(
                        move |_, w, cx| {
                            cx.global_mut::<Settings>()
                                .update_preferences(|p| set_hidden(p, !hidden));
                            save_settings(w, cx);
                            cx.refresh_windows();
                        },
                    ));
                }
                menu
            });
        let pick = self
            .log
            .current()
            .is_some_and(|row| self.data.status.head.oid() != Some(&row.oid));
        let go_to = tr("Go to Hash or Branch…", "跳转到提交或分支…");
        let tools = h_flex()
            .flex_grow(1.)
            .flex_shrink_0()
            .justify_end()
            .gap(px(2.))
            .when(self.log.filter_active() || self.log.scope.is_some(), |el| {
                el.child(
                    tool(
                        "clear-filters",
                        Glyph::FunnelX,
                        tr("Clear filters", "清除筛选"),
                    )
                    .with_size(px(20.))
                    .on_click(cx.listener(|this, _, w, cx| this.reset_filters(w, cx))),
                )
            })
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
                            .with_size(px(20.))
                            .on_click(cx.listener(|this, _, w, cx| this.undo_file_rewrite(w, cx))),
                    )
                },
            )
            .child(
                tool(
                    "refresh-log",
                    Glyph::RefreshCw,
                    tr("Refresh log", "刷新提交记录"),
                )
                .with_size(px(20.))
                .disabled(self.refreshing || self.busy.is_some())
                .on_click(cx.listener(|this, _, w, cx| this.refresh(true, w, cx))),
            )
            .child(
                tool(
                    "cherry-pick",
                    Glyph::Cherry,
                    tr("Cherry-Pick…", "拣选提交…"),
                )
                .with_size(px(20.))
                .disabled(!pick || self.busy.is_some())
                .on_click(cx.listener(|this, _, w, cx| {
                    if let Some(oid) = this.log.selected_oid() {
                        this.integration_confirm(IntegrationAction::CherryPick(oid), w, cx);
                    }
                })),
            )
            .child(view)
            .child(
                tool("go-to-revision", Glyph::Search, go_to)
                    .with_size(px(20.))
                    .on_click(cx.listener(|this, _, w, cx| this.go_to_form(w, cx))),
            )
            .child(
                tool(
                    "inspect",
                    Glyph::PanelRight,
                    tr("Commit details", "提交详情"),
                )
                .with_size(px(20.))
                .selected(details)
                .on_click(cx.listener(|this, _, w, cx| this.toggle_details(w, cx))),
            );
        self.log_filters(cx)
            .bg(p.paper)
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap(px(3.))
                    .child(sort)
                    .child(div().w(px(1.)).h(px(18.)).bg(p.line))
                    .child(
                        tool(
                            "new-log-tab",
                            Glyph::SquarePlus,
                            tr("Open new log tab", "新建日志标签页"),
                        )
                        .with_size(px(20.))
                        .on_click(cx.listener(|this, _, w, cx| this.new_log_tab(w, cx))),
                    ),
            )
            .child(tools)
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
            .project
            .bookmarks;
        if !marks.remove(oid) {
            marks.insert(oid.into());
        }
        self.save_project(window, cx);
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
        project: Option<(&ProjectLog, usize)>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        let options = prefs(cx);
        let head = self.data.status.head.oid() == Some(&row.oid);
        let position = project.map_or(index, |(_, pos)| pos);
        let placement = project.map(|(log, pos)| &log.rows[pos]);
        let last_lane = project.map_or(self.log.last_lane, |(log, _)| log.last_lane);
        let selected = (project.is_none() || self.active)
            && (self.log.selected == Some(index) || self.log.compare.as_ref() == Some(&row.oid));
        let marks = &cx.global::<Settings>().repositories[self.session.root()]
            .project
            .bookmarks;
        let marked = marks.contains(&row.oid);
        let owner = cx.weak_entity();
        let oid = row.oid.clone();
        let width = f32::from(width);
        let lanes = (width * 0.15).min(158.);
        let merge = row.parent_oids.len() > 1;
        let mut content = h_flex()
            .id(("commit", position))
            .h(px(26.))
            .w_full()
            .text_size(px(13.))
            .gap(px(6.))
            .pr(px(12.))
            .cursor_pointer()
            .overflow_hidden()
            .when(merge && !selected, |el| el.text_color(p.muted))
            .when_else(
                selected,
                |el| el.bg(p.accent_light),
                |el| el.hover(|el| el.bg(p.hover)),
            )
            .when(selected && !p.light, |el| {
                el.relative().child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(2.))
                        .bg(p.accent),
                )
            })
            .when_some(placement, |el, entry| {
                let root = self.root_label();
                el.child(
                    div()
                        .id(("log-root", position))
                        .aria_label(root.clone())
                        .ml(px(3.))
                        .w(px(4.))
                        .h_full()
                        .flex_shrink_0()
                        .rounded(px(2.))
                        .bg(Self::root_color(entry.root, cx))
                        .test_support()
                        .tooltip(move |w, cx| Tooltip::new(root.clone()).build(w, cx)),
                )
            })
            .child(draw_graph(row, head, last_lane, lanes, placement, cx))
            .child(
                label(row.summary.clone())
                    .flex_1()
                    .id(("summary", position))
                    .aria_label(row.summary.clone())
                    .test_support(),
            )
            .when(marked, |el| {
                el.child(icon(Glyph::Bookmark).text_color(p.warn))
            });
        if let Some(badges) = self.log.badges.get(&row.oid)
            && let Some(first) = badges.first()
        {
            let refs = badges.join(", ");
            let color = if head { p.lanes[2] } else { p.lanes[1] };
            content = content.child(
                h_flex()
                    .id(("commit-refs", position))
                    .flex_shrink_0()
                    .gap(px(3.))
                    .child(icon(Glyph::Tag).size(px(13.)).text_color(color))
                    .when(width >= 400., |el| {
                        el.child(
                            key_label(first.clone(), cx)
                                .text_ellipsis_start()
                                .max_w(px((width * 0.15).min(150.))),
                        )
                    })
                    .when(badges.len() > 1, |el| {
                        el.child(key_label(format!("+{}", badges.len() - 1), cx))
                    })
                    .tooltip(move |w, cx| Tooltip::new(refs.clone()).build(w, cx)),
            );
        }
        content
            .when(!options.hide_author && width >= 330., |el| {
                el.child(
                    label(row.author_name.clone())
                        .when(!p.light && !selected, |el| el.text_color(p.muted))
                        .flex_shrink_0()
                        .w(px(if width >= 690. { 98. } else { 76. })),
                )
            })
            .when(!options.hide_date && width >= 490., |el| {
                el.child(
                    label(log_date(row.committed_at, cx))
                        .when(!p.light && !selected, |el| el.text_color(p.muted))
                        .flex_shrink_0()
                        .w(px(123.)),
                )
            })
            .when(!options.hide_hash && width >= 700., |el| {
                el.child(
                    key_label(short_oid(&row.oid).to_owned(), cx)
                        .font_family("JetBrains Mono")
                        .flex_shrink_0()
                        .w(px(65.)),
                )
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                this.show_log(w, cx);
                if !this.active {
                    cx.emit(WorkbenchEvent::Activate);
                }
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
                        Self::root_menu_item(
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
        if let Some(project) = self.combined_log(cx)
            && self.project_log_key(&project, event, window, cx)
        {
            cx.stop_propagation();
            return;
        }
        let current = self.log.selected.unwrap_or(0);
        let count = self.log.rows().len();
        let index = match event.keystroke.key.as_str() {
            "up" => current.saturating_sub(1),
            "down" => self.log.selected.map_or(0, |index| index + 1),
            "escape" => {
                self.log.selected = None;
                self.log.compare = None;
                self.log.details = None;
                self.log.identity = None;
                self.log.file = None;
                self.log.signature = None;
                cx.notify();
                cx.stop_propagation();
                return;
            }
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
        let project = self.combined_log(cx);
        let count = project
            .as_ref()
            .map_or_else(|| self.log.rows().len(), |log| log.rows.len());
        let mut view = v_flex()
            .size_full()
            .bg(p.surface)
            .min_h_0()
            .font_family(Region::History.font(cx))
            .child(self.log_toolbar(window, cx));
        if let Some(path) = &self.log.filters.path
            && (self.log.filters.follow || self.log.filters.lines.is_some())
        {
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
            let scroll = project
                .as_ref()
                .map_or_else(|| self.log.scroll.clone(), |log| log.scroll.clone());
            let handle = scroll.clone();
            let roots = Projects::roots(cx)
                .iter()
                .map(Entity::downgrade)
                .collect::<Vec<_>>();
            let list = uniform_list("git-log", count, move |range, window, cx| {
                if range.end + 20 >= count {
                    let more = match &project {
                        Some(log) => log.next_root.and_then(|root| roots.get(root)),
                        None => Some(&owner),
                    };
                    if let Some(target) = more {
                        let _ = target.update(cx, |this, cx| this.load_log(true, window, cx));
                    }
                }
                let width = handle.0.borrow().base_handle.bounds().size.width;
                range
                    .filter_map(|pos| {
                        let (source, index) = if let Some(log) = &project {
                            let entry = log.rows.get(pos)?;
                            (roots.get(entry.root)?, entry.index)
                        } else {
                            (&owner, pos)
                        };
                        source
                            .update(cx, |this, cx| {
                                let row = this.log.rows().get(index)?;
                                Some(this.history_row(
                                    index,
                                    row,
                                    width,
                                    project.as_deref().map(|log| (log, pos)),
                                    cx,
                                ))
                            })
                            .ok()
                            .flatten()
                    })
                    .collect::<Vec<_>>()
            })
            .track_scroll(&scroll)
            .size_full();
            view = view.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .track_focus(&self.log.focus)
                    .key_context("GitLog")
                    .on_key_down(cx.listener(Self::log_key))
                    .child(list),
            );
        }
        view.into_any_element()
    }
}
