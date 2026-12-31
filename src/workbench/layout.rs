use bushlark_core::{RepositoryOperation as Op, TodoAction};
use gpui_kit::component::{
    ElementExt, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{DropdownMenu, PopupMenu},
    resizable::{ResizableState, h_resizable, resizable_panel, v_resizable},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{
    CompactPane, Panel, Workbench,
    files::PathAction,
    rail::{Slot, Tool},
    tabs::Document,
};
use crate::settings::{Translate, language, prefs};
use crate::shortcuts::*;
use crate::ui::{
    copy_text, icon, label, menu_item,
    theme::{Region, palette},
    title_button, tool,
};

impl Panel {
    pub(super) fn name(self, tr: Translate) -> &'static str {
        match self {
            Self::Changes => tr("Commit", "提交"),
            Self::Stashes => tr("Stashes", "贮藏"),
            Self::Shelves => tr("Shelf", "搁置"),
            Self::Submodules => tr("Submodules", "子模块"),
            Self::Worktrees => tr("Worktrees", "工作树"),
            Self::Remotes => tr("Remotes", "远程仓库"),
        }
    }
}

impl Workbench {
    pub(super) fn open_panel(&mut self, panel: Panel, w: &mut Window, cx: &mut Context<Self>) {
        self.panel = panel;
        self.show_tool(Tool::Commit, w, cx);
        self.update_panel(w, cx);
    }

    pub(super) fn wide_document(&self) -> bool {
        self.active_tab.is_some_and(|i| self.tabs[i].wide())
    }

    pub(super) fn has_side(&self, window: &Window) -> bool {
        let width = self.work_width(window);
        let room = width >= px(915.) || self.compact_pane == CompactPane::Tools;
        let visible =
            self.rail.active(Slot::Top).is_some() || self.rail.active(Slot::Lower).is_some();
        room && visible && width >= px(720.) && !self.wide_document()
    }

    pub(super) fn side_width(&self, w: &Window) -> Pixels {
        (self.work_width(w) * 0.263).clamp(px(290.), px(850.))
    }

    fn log_space(&self, window: &Window) -> Pixels {
        let side = if self.has_side(window) {
            px(275.)
        } else {
            px(0.)
        };
        self.work_width(window) - side
    }

    pub(super) fn branches_visible(&self, window: &Window) -> bool {
        let requested = self
            .branches_open
            .unwrap_or(self.work_width(window) >= px(1140.));
        let required = if self.compact_pane == CompactPane::Details {
            px(840.)
        } else {
            px(640.)
        };
        requested && self.log_space(window) >= required
    }

    pub(super) fn details_visible(&self, window: &Window) -> bool {
        let required = if self.branches_visible(window) {
            px(840.)
        } else {
            px(640.)
        };
        self.inspector && self.log_space(window) >= required
    }

    pub(super) fn toggle_details(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.inspector = !self.details_visible(w);
        if self.inspector && self.work_width(w) < px(640.) {
            self.notifications_open = false;
        }
        self.compact_pane = if self.inspector {
            CompactPane::Details
        } else {
            CompactPane::Tools
        };
        cx.notify();
    }

    pub(super) fn open_branches(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_log(w, cx);
        if self.work_width(w) < px(640.) {
            self.notifications_open = false;
        }
        self.branches_open = Some(true);
        self.compact_pane = CompactPane::Branches;
        self.branch_filter.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(super) fn toggle_branches(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.branches_visible(w) {
            self.branches_open = Some(false);
            self.compact_pane = CompactPane::Tools;
            self.log.focus.focus(w, cx);
            cx.notify();
        } else {
            self.open_branches(w, cx);
        }
    }

    fn operation_menu(mut menu: PopupMenu, focus: FocusHandle, tr: Translate) -> PopupMenu {
        for item in git_actions(tr) {
            menu = match item {
                MenuItem::Action { name, action, .. } => menu.menu(name, action),
                MenuItem::Separator => menu.separator(),
                _ => menu,
            };
        }
        menu.action_context(focus).max_h(px(520.)).scrollable(true)
    }

    pub fn title_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let roots = self.root_switcher(cx);
        let sync = self
            .data
            .info
            .upstream
            .as_ref()
            .map(|s| {
                let mut text = String::new();
                if s.behind > 0 {
                    text.push_str(&format!(" ↓{}", s.behind));
                }
                if s.ahead > 0 {
                    text.push_str(&format!(" ↑{}", s.ahead));
                }
                text
            })
            .unwrap_or_default();
        let upstream = self
            .data
            .info
            .upstream
            .as_ref()
            .and_then(|upstream| {
                self.data.references.iter().find(|reference| {
                    reference.kind == bushlark_core::HistoryRefKind::Remote
                        && reference.name == upstream.name
                })
            })
            .cloned();
        let owner = cx.weak_entity();
        let head = self
            .data
            .references
            .iter()
            .find(|r| r.kind == bushlark_core::HistoryRefKind::Local && self.branch == r.name)
            .cloned();
        let branch = Button::new("branch")
            .small()
            .w_full()
            .h(px(30.))
            .ghost()
            .tooltip(self.branch.clone())
            .accessibility_label(self.branch.clone())
            .child(
                h_flex()
                    .min_w_0()
                    .w_full()
                    .gap(px(6.))
                    .child(icon(Glyph::GitBranch).size(px(16.)).text_color(p.ink))
                    .child(
                        label(self.branch.clone())
                            .max_w(px(374.))
                            .text_ellipsis_start()
                            .text_color(p.ink)
                            .text_size(px(13.))
                            .font_weight(FontWeight::NORMAL),
                    )
                    .child(icon(Glyph::ChevronDown).size(px(12.)).text_color(p.muted)),
            )
            .dropdown_menu(move |menu, window, cx| {
                let choices = owner.clone();
                let menu = menu
                    .submenu(
                        tr("Switch Branch", "切换分支"),
                        window,
                        cx,
                        move |menu, _, cx| {
                            let Some(view) = choices.upgrade() else {
                                return menu;
                            };
                            view.read(cx).switch_branch_menu(menu, &choices, cx)
                        },
                    )
                    .item(
                        menu_item(
                            &owner,
                            tr("Show Branches", "查看分支"),
                            |this, w, cx| {
                                this.open_branches(w, cx);
                            },
                        )
                        .icon(icon(Glyph::GitBranch)),
                    )
                    .separator();
                if let Some(head) = &head {
                    owner
                        .read_with(cx, |this, cx| this.branch_menu(menu, head, &owner, cx))
                        .unwrap()
                } else {
                    menu.item(menu_item(
                        &owner,
                        tr("New Branch…", "新建分支…"),
                        |this, w, cx| this.create_branch(None, w, cx),
                    ))
                }
            });
        let sync_buttons = h_flex()
            .flex_shrink_0()
            .gap(px(10.))
            .child(
                title_button(
                    "pull",
                    Glyph::ArrowDownLeft,
                    hint(tr("Update Project…", "更新项目…"), &OpenPull, cx),
                    p,
                )
                .on_click(cx.listener(|this, _, w, cx| this.pull_form(None, w, cx))),
            )
            .child(
                title_button(
                    "push",
                    Glyph::ArrowUpRight,
                    hint(tr("Push…", "推送…"), &OpenPush, cx),
                    p,
                )
                .on_click(cx.listener(|this, _, w, cx| this.push_form(w, cx))),
            );
        h_flex()
            .gap(px(11.))
            .flex_1()
            .min_w_0()
            .text_color(p.muted)
            .child(sync_buttons)
            .children(roots)
            .child(div().flex_initial().min_w(px(80.)).child(branch))
            .when_some(upstream.filter(|_| !sync.is_empty()), |el, reference| {
                el.child(
                    Button::new("ahead-behind")
                        .small()
                        .ghost()
                        .label(sync)
                        .tooltip(tr("Incoming and outgoing commits", "传入与传出提交"))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.compare_branches(reference.clone(), w, cx)
                        })),
                )
            })
            .into_any_element()
    }

    fn tool_panel(
        &self,
        tool: Tool,
        split: &Entity<ResizableState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let content = match tool {
            Tool::Commit => self.sidebar_view(cx),
            Tool::Project => self.project_panel(split.clone(), cx),
            Tool::Terminal => self.terminal_panel(cx),
            Tool::Git => self.console_panel(cx),
        };
        let p = palette(cx);
        let panel = self.rail.panel_bounds(tool);
        div()
            .size_full()
            .rounded(px(9.))
            .on_prepaint(panel)
            .when(p.glass, |panel| {
                panel.border_1().border_color(p.ink.opacity(0.13))
            })
            .overflow_hidden()
            .bg(if p.light {
                p.surface
            } else if p.glass && matches!(tool, Tool::Commit | Tool::Project) {
                p.surface.opacity(0.72)
            } else {
                p.paper
            })
            .capture_any_mouse_down(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                if event.button == MouseButton::Left && this.rail.focused != Some(tool) {
                    this.rail.show(tool);
                    cx.notify();
                }
            }))
            .child(content)
            .into_any_element()
    }

    fn left_tools(
        &self,
        window: &Window,
        split: &Entity<ResizableState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (upper, lower) = match self.rail.side_tools(window) {
            [Some(upper), Some(lower)] => (upper, lower),
            [Some(tool), None] | [None, Some(tool)] => return self.tool_panel(tool, split, cx),
            [None, None] => return div().into_any_element(),
        };
        let bottom = self.rail.active(Slot::Bottom).is_some();
        let (lower_height, compact) = self.rail.side_split(window, upper, lower);
        let key = format!("left-tools-{upper:?}-{lower:?}-{compact}-{bottom}");
        v_resizable(SharedString::from(key))
            .child(
                resizable_panel()
                    .size_range(upper.min_side_height()..px(4000.))
                    .child(
                        div()
                            .size_full()
                            .pb(px(5.))
                            .child(self.tool_panel(upper, split, cx)),
                    ),
            )
            .child(
                resizable_panel()
                    .size(lower_height)
                    .size_range(lower.min_side_height()..px(4000.))
                    .child(self.tool_panel(lower, split, cx)),
            )
            .into_any_element()
    }

    fn notification_width(&self, w: &Window) -> Pixels {
        if self.notifications_open {
            px((f32::from(w.viewport_size().width) * 0.22).clamp(252., 408.))
        } else {
            px(0.)
        }
    }

    pub(super) fn work_width(&self, w: &Window) -> Pixels {
        w.viewport_size().width - self.notification_width(w)
    }

    fn tool_windows(&self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let content = self.center(w, cx);
        let top = if self.notifications_open {
            h_resizable("notification-split")
                .child(
                    resizable_panel()
                        .size_range(px(365.)..px(8000.))
                        .child(div().size_full().pr(px(5.)).child(content)),
                )
                .child(
                    resizable_panel()
                        .size(self.notification_width(w))
                        .size_range(px(224.)..px(680.))
                        .child(self.notifications(cx)),
                )
                .into_any_element()
        } else {
            content
        };
        let Some(bottom) = self.rail.active(Slot::Bottom) else {
            return top;
        };
        let min_top = self.rail.min_top_height(w);
        let key = ("bottom-tools", usize::from(bottom == Tool::Commit));
        let split = w.use_keyed_state(key, cx, |_, _| ResizableState::default());
        v_resizable(key)
            .with_state(&split)
            .child(
                resizable_panel()
                    .size_range(min_top..px(4000.))
                    .child(div().size_full().pb(px(5.)).child(top)),
            )
            .child(
                resizable_panel()
                    .size(bottom.bottom_height(w))
                    .size_range(bottom.min_bottom_height()..px(3200.))
                    .child(self.tool_panel(bottom, &split, cx)),
            )
            .into_any_element()
    }

    pub(super) fn log_workspace(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let width = f32::from(self.work_width(window));
        let branches = self.branches_visible(window);
        let details = self.details_visible(window);
        let p = palette(cx);
        let mut columns = h_resizable(("log-columns", branches as usize * 2 + details as usize));
        if branches {
            columns = columns.child(
                resizable_panel()
                    .size(px((width * 0.142).clamp(188., 480.)))
                    .size_range(px(156.)..px(710.))
                    .child(
                        div()
                            .size_full()
                            .bg(p.paper)
                            .border_r_1()
                            .border_color(p.line)
                            .font_family(Region::Sidebar.font(cx))
                            .child(self.branch_view(cx)),
                    ),
            );
        }
        columns = columns.child(
            resizable_panel()
                .size_range(px(302.)..px(6400.))
                .child(self.log_view(window, cx)),
        );
        if details {
            columns = columns.child(
                resizable_panel()
                    .size(px((width * 0.165).clamp(226., 620.)))
                    .size_range(px(190.)..px(890.))
                    .child(self.details_view(cx)),
            );
        }
        h_flex()
            .size_full()
            .child(self.branch_toolbar(branches, cx))
            .child(div().flex_1().min_w_0().h_full().child(columns))
            .into_any_element()
    }

    fn center(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let side = self.has_side(window);
        let log_below = prefs(cx).bottom_log && self.active_tab.is_some() && !self.wide_document();
        let body = self.active_document(window, cx);
        let body = if log_below {
            v_resizable("bottom-log")
                .child(
                    resizable_panel()
                        .size_range(px(140.)..px(4000.))
                        .child(body),
                )
                .child(
                    resizable_panel()
                        .size(px(284.))
                        .size_range(px(150.)..px(2500.))
                        .child(self.log_workspace(window, cx)),
                )
                .into_any_element()
        } else {
            body
        };
        let focus = self.focus.clone();
        let tr = language(cx);
        let content = v_flex()
            .size_full()
            .bg(p.surface)
            .rounded(px(9.))
            .when(p.glass, |panel| {
                panel.border_1().border_color(p.ink.opacity(0.13))
            })
            .overflow_hidden()
            .child(
                h_flex()
                    .w_full()
                    .h(px(40.))
                    .flex_shrink_0()
                    .pr_2()
                    .border_b_1()
                    .border_color(p.line)
                    .child(div().flex_1().min_w_0().child(self.tab_bar(cx)))
                    .child(
                        tool(
                            "git-menu",
                            Glyph::EllipsisVertical,
                            tr("Git Actions", "Git 操作"),
                        )
                        .dropdown_menu(move |menu, _, _| {
                            Self::operation_menu(menu, focus.clone(), tr)
                        }),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(body),
            );
        let main = div().size_full().min_w_0();
        if !side {
            return main.child(content).into_any_element();
        }
        let side_width = self.side_width(window);
        let compact = side_width == px(290.);
        let mut min_body = 345.;
        if self.active_tab.is_none() || log_below {
            if self.branches_visible(window) {
                min_body += 156.;
            }
            if self.details_visible(window) {
                min_body += 190.;
            }
        }
        let key = ("workbench-columns", usize::from(compact));
        let split = window.use_keyed_state(key, cx, |_, _| ResizableState::default());
        main.child(
            h_resizable(key)
                .with_state(&split)
                .child(
                    resizable_panel()
                        .size(side_width)
                        .size_range(px(278.)..px(1024.))
                        .child(
                            div()
                                .size_full()
                                .pr(px(5.))
                                .child(self.left_tools(window, &split, cx)),
                        ),
                )
                .child(
                    resizable_panel()
                        .size_range(px(min_body)..px(7600.))
                        .child(content),
                ),
        )
        .into_any_element()
    }

    fn status_bar(&self, cx: &Context<Self>) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        let status = if let Some(busy) = &self.busy {
            format!("{busy}…")
        } else if self.refreshing || self.log.loading {
            tr("Loading…", "正在读取…").to_owned()
        } else {
            let (commits, has_more) = if let Some(log) = self.combined_log(cx) {
                (log.rows.len(), log.next_root.is_some())
            } else {
                (
                    self.log.rows().len(),
                    self.log.page.as_ref().is_some_and(|p| !p.exhausted),
                )
            };
            let files = self.data.status.files.len();
            let more = if has_more { "+" } else { "" };
            let history = if commits == 1 {
                tr("commit", "个提交")
            } else {
                tr("commits", "个提交")
            };
            let status = if files == 1 {
                tr("change", "项变更")
            } else {
                tr("changes", "项变更")
            };
            format!("{commits}{more} {history}   {files} {status}")
        };
        h_flex()
            .h(px(24.))
            .text_color(if p.glass { p.ink } else { p.muted })
            .w_full()
            .gap_2()
            .px_3()
            .flex_shrink_0()
            .text_size(px(11.5))
            .child(icon(Glyph::FolderGit2).size(px(13.)))
            .child(
                label(self.session.root().to_string_lossy().to_string())
                    .text_ellipsis_start()
                    .flex_1(),
            )
            .child(label(status))
            .into_any_element()
    }

    fn focus_log_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_log(w, cx);
        self.log.search.focus_handle(cx).focus(w, cx);
        self.log
            .search
            .update(cx, |field, cx| field.select_all(w, cx));
    }

    fn focused_path(&self, w: &Window, cx: &App) -> Option<(String, Option<String>)> {
        if self.tool_visible(Tool::Project, w)
            && self.files.focus_handle(cx).contains_focused(w, cx)
        {
            let files = self.files.read(cx);
            let path = files.selected_file()?;
            return Some((path.to_string_lossy().into_owned(), files.revision.clone()));
        }
        self.selected_path(cx)
    }

    pub(super) fn selected_path(&self, cx: &App) -> Option<(String, Option<String>)> {
        if let Some(tab) = self.active_tab.and_then(|i| self.tabs.get(i)) {
            match tab {
                Document::Edit { file, .. } => return Some((file.path.clone(), None)),
                Document::Snapshot { file, .. } => {
                    return Some((file.path.clone(), Some(file.oid.clone())));
                }
                Document::Picture { path, revision, .. } => {
                    return Some((path.clone(), revision.clone()));
                }
                Document::Index { title, .. } => return Some((title.clone(), None)),
                Document::Blame(view) => return Some((view.read(cx).current.path.clone(), None)),
                _ => {}
            }
        }
        if let Some(doc) = self.active_tab.map(|i| &self.tabs[i])
            && let Document::Diff(view) = doc
        {
            use super::diff::Origin;
            let content = &view.read(cx).content;
            match &content.source {
                Origin::Change { .. } | Origin::Clean { .. } => {
                    return Some((content.title.clone(), None));
                }
                Origin::Commit { path, oid } => return Some((path.clone(), Some(oid.clone()))),
                _ => {}
            }
        }
        if let Some(details) = &self.log.details
            && let Some(file) = self.log.file.and_then(|i| details.files.get(i))
        {
            return Some((file.path.clone(), Some(details.oid.clone())));
        }
        self.data
            .status
            .files
            .iter()
            .find(|f| Some(&f.id) == self.selected_file.as_ref())
            .map(|f| (f.path.clone(), None))
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        v_flex()
            .size_full()
            .text_color(p.ink)
            .font_family(Region::Interface.font(cx))
            .track_focus(&self.focus)
            .key_context("Workbench")
            .on_action(cx.listener(|this, _: &NewFile, w, cx| this.new_entry(false, w, cx)))
            .on_action(cx.listener(|this, _: &NewDirectory, w, cx| this.new_entry(true, w, cx)))
            .on_action(cx.listener(|this, _: &Refresh, w, cx| this.refresh(true, w, cx)))
            .on_action(cx.listener(|this, _: &RunCommand, w, cx| this.run_command(w, cx)))
            .on_action(
                cx.listener(|this, _: &CloseTerminal, w, cx| this.close_focused_terminal(w, cx)),
            )
            .on_action(cx.listener(|this, _: &GoToRevision, w, cx| this.go_to_form(w, cx)))
            .on_action(cx.listener(|this, _: &NewLogTab, w, cx| this.new_log_tab(w, cx)))
            .on_action(cx.listener(|this, _: &ToggleDetails, w, cx| this.toggle_details(w, cx)))
            .on_action(cx.listener(|this, _: &AddSubmodule, w, cx| this.add_module(w, cx)))
            .on_action(cx.listener(|this, _: &ShowSubmodules, w, cx| {
                this.open_panel(Panel::Submodules, w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &RevealProject, _, cx| cx.reveal_path(this.session.root())),
            )
            .on_action(cx.listener(|this, _: &RevealProjectSettings, _, cx| {
                cx.reveal_path(&this.project_root.join(".bushlark"))
            }))
            .on_action(cx.listener(|this, _: &SaveAll, w, cx| this.save_all(w, cx)))
            .on_action(cx.listener(|this, _: &CopyPath, w, cx| {
                let mut path = this.session.root().to_owned();
                if let Some((file, _)) = this.focused_path(w, cx) {
                    path.push(file);
                }
                copy_text(path.display().to_string(), cx);
            }))
            .on_action(cx.listener(|this, _: &ShowLog, w, cx| this.show_log(w, cx)))
            .on_action(
                cx.listener(|this, _: &ShowChanges, w, cx| this.open_panel(Panel::Changes, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowBranches, w, cx| this.open_branches(w, cx)))
            .on_action(
                cx.listener(|this, _: &ManageRemotes, w, cx| {
                    this.open_panel(Panel::Remotes, w, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ShowWorktrees, w, cx| {
                this.open_panel(Panel::Worktrees, w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ShowStash, w, cx| this.open_panel(Panel::Stashes, w, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleSidebar, w, cx| this.toggle_sidebar(w, cx)))
            .on_action(cx.listener(|this, _: &ShowConsole, w, cx| this.show_console(w, cx)))
            .on_action(cx.listener(|this, _: &ShowBookmarks, w, cx| this.show_bookmarks(w, cx)))
            .on_action(
                cx.listener(|this, _: &ShowTerminal, w, cx| {
                    this.toggle_tool(Tool::Terminal, w, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &NewTerminal, w, cx| this.new_terminal(None, w, cx)))
            .on_action(cx.listener(|this, _: &ShowOperations, w, cx| this.quick_actions(w, cx)))
            .on_action(cx.listener(|this, _: &RepositoryIdentity, w, cx| this.identity_form(w, cx)))
            .on_action(cx.listener(|this, _: &FocusMessage, w, cx| this.focus_message(w, cx)))
            .on_action(cx.listener(|this, _: &MessageHistory, w, cx| this.message_history(w, cx)))
            .on_action(cx.listener(|this, _: &MoveToList, w, cx| this.move_to_list(w, cx)))
            .on_action(cx.listener(|this, _: &AddFile, w, cx| {
                this.stage_selection(w, cx);
            }))
            .on_action(cx.listener(|this, _: &Rollback, w, cx| {
                this.rollback_selection(w, cx);
            }))
            .on_action(cx.listener(|this, _: &Commit, w, cx| this.submit_commit(false, w, cx)))
            .on_action(cx.listener(|this, _: &CommitPush, w, cx| this.submit_commit(true, w, cx)))
            .on_action(cx.listener(|this, _: &ToggleAmend, w, cx| this.toggle_amend(w, cx)))
            .on_action(cx.listener(|this, _: &Fetch, w, cx| {
                this.op("git fetch", Op::Fetch { remote: None }, w, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenPull, w, cx| this.pull_form(None, w, cx)))
            .on_action(cx.listener(|this, _: &OpenPush, w, cx| this.push_form(w, cx)))
            .on_action(cx.listener(|this, _: &NewBranch, w, cx| this.create_branch(None, w, cx)))
            .on_action(cx.listener(|this, _: &NewTag, w, cx| this.create_tag(None, w, cx)))
            .on_action(cx.listener(|this, _: &NewShelf, w, cx| this.shelve_selected(w, cx)))
            .on_action(
                cx.listener(|this, _: &ShowShelves, w, cx| this.open_panel(Panel::Shelves, w, cx)),
            )
            .on_action(cx.listener(|this, _: &CheckoutRevision, w, cx| {
                this.checkout_revision("HEAD".into(), w, cx)
            }))
            .on_action(cx.listener(|this, _: &NewStash, w, cx| this.stash_form(vec![], w, cx)))
            .on_action(cx.listener(|this, _: &NewWorktree, w, cx| this.worktree_form(None, w, cx)))
            .on_action(cx.listener(|this, _: &OpenMerge, w, cx| {
                this.integration_form(false, String::new(), w, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenRebase, w, cx| {
                this.integration_form(true, String::new(), w, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ShowReset, w, cx| this.reset_form("HEAD".into(), w, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowConflicts, w, cx| this.first_conflict(w, cx)))
            .on_action(cx.listener(|this, _: &ApplyPatch, w, cx| this.apply_patch(w, cx)))
            .on_action(cx.listener(|this, _: &CompareAll, w, cx| this.combined(w, cx)))
            .on_action(cx.listener(|this, _: &BrowseFiles, w, cx| {
                this.browse_files(None, w, cx);
                this.files.update(cx, |files, cx| files.search(true, w, cx));
            }))
            .on_action(cx.listener(|this, _: &ComparePaths, w, cx| this.compare_paths(w, cx)))
            .on_action(cx.listener(|this, _: &OpenDiff, w, cx| this.open_selected_diff(w, cx)))
            .on_action(cx.listener(|this, _: &NextFile, w, cx| this.step_file(None, true, w, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousFile, w, cx| this.step_file(None, false, w, cx)),
            )
            .on_action(cx.listener(|this, _: &SaveFile, w, cx| this.save_file(w, cx)))
            .on_action(cx.listener(|this, _: &ShowBlame, w, cx| {
                if let Some((path, oid)) = this.focused_path(w, cx) {
                    this.project_file_action(PathAction::Blame, path.into(), oid, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &ShowHistory, w, cx| {
                if let Some((path, oid)) = this.focused_path(w, cx) {
                    this.project_file_action(PathAction::History, path.into(), oid, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &EditMessage, w, cx| {
                if let Some(oid) = this.log.selected_oid() {
                    this.rewrite(oid, Some(TodoAction::Reword), w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &CopyHash, _, cx| {
                if let Some(oid) = this.log.selected_oid() {
                    copy_text(oid, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &SearchHistory, w, cx| {
                if this.tool_visible(Tool::Project, w)
                    && this.files.focus_handle(cx).contains_focused(w, cx)
                {
                    this.files.update(cx, |files, cx| files.search(true, w, cx));
                    return;
                }
                if this.tool_visible(Tool::Commit, w)
                    && this.panel == Panel::Changes
                    && this.changes_focus.is_focused(w)
                {
                    if this.show_filter {
                        this.file_filter.focus_handle(cx).focus(w, cx);
                    } else {
                        this.toggle_filter(w, cx);
                    }
                    return;
                }
                this.focus_log_search(w, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusLogSearch, w, cx| {
                this.focus_log_search(w, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, w, cx| {
                if this.terminal_focused(w, cx) {
                    this.close_focused_terminal(w, cx);
                } else if let Some(index) = this.active_tab {
                    this.close_tab(index, w, cx)
                } else if this.active_log != 0 {
                    this.close_log_tab(this.active_log, w, cx);
                } else {
                    cx.propagate()
                }
            }))
            .children(self.recovery(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_drop(cx.listener(Self::drop_tool))
                    .child(self.rail(window, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .on_prepaint(self.rail.content_bounds())
                            .child(self.tool_windows(window, cx)),
                    )
                    .child(self.activity_rail(cx)),
            )
            .child(self.status_bar(cx))
    }
}
