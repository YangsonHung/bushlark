use bushlark_core::{RepositoryOperation as Op, TodoAction};
use gpui_kit::component::{
    Selectable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{DropdownMenu, PopupMenu},
    resizable::{h_resizable, resizable_panel, v_resizable},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{Panel, Workbench, tabs::Document};
use crate::settings::{Translate, language, prefs};
use crate::shortcuts::*;
use crate::ui::{
    copy_text, icon, label,
    theme::{Region, palette},
    tool,
};

impl Panel {
    pub(super) fn name(self, tr: Translate) -> &'static str {
        match self {
            Self::Changes => tr("Commit", "提交"),
            Self::Files => tr("Files", "文件"),
            Self::Branches => tr("Branches", "分支"),
            Self::Stashes => tr("Stashes", "贮藏"),
            Self::Shelves => tr("Shelf", "搁置"),
            Self::Worktrees => tr("Worktrees", "工作树"),
            Self::Remotes => tr("Remotes", "远程仓库"),
        }
    }
}

impl Workbench {
    pub(super) fn open_panel(&mut self, panel: Panel, w: &mut Window, cx: &mut Context<Self>) {
        self.panel = panel;
        self.sidebar = true;
        self.update_panel(w, cx);
        if self.active_tab.is_some_and(|i| self.tabs[i].wide()) {
            self.active_tab = None;
        }
        match panel {
            Panel::Branches => self.branch_filter.focus_handle(cx).focus(w, cx),
            Panel::Files => self.files.focus_handle(cx).focus(w, cx),
            _ => self.focus.focus(w, cx),
        }
        cx.notify();
    }

    fn rail(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        v_flex()
            .items_center()
            .w(px(40.))
            .flex_shrink_0()
            .h_full()
            .pt_1()
            .gap_2()
            .children(
                [
                    (Panel::Changes, Glyph::GitCommitHorizontal, "changes-panel"),
                    (Panel::Branches, Glyph::GitBranch, "branches-panel"),
                    (Panel::Files, Glyph::Folder, "files-panel"),
                    (Panel::Worktrees, Glyph::FolderGit2, "trees-panel"),
                    (Panel::Remotes, Glyph::Cloud, "remotes-panel"),
                ]
                .into_iter()
                .map(|(panel, glyph, id)| {
                    let commit_panel = panel == Panel::Changes
                        && matches!(self.panel, Panel::Stashes | Panel::Shelves);
                    let selected = (self.panel == panel || commit_panel) && self.sidebar;
                    let button = Button::new(id)
                        .ghost()
                        .selected(selected)
                        .tooltip(panel.name(tr))
                        .icon(icon(glyph).size(px(18.)).text_color(if selected {
                            p.accent
                        } else {
                            p.ink
                        }))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if selected
                                && !commit_panel
                                && !this.active_tab.is_some_and(|i| this.tabs[i].wide())
                            {
                                this.sidebar = false;
                                cx.notify();
                            } else {
                                this.open_panel(panel, w, cx);
                            }
                        }));
                    let count = self.data.status.files.len();
                    div().relative().child(button).when(
                        panel == Panel::Changes && count > 0,
                        |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .top(px(-4.))
                                    .right(px(-5.))
                                    .min_w(px(15.))
                                    .h(px(14.))
                                    .px(px(3.))
                                    .rounded_full()
                                    .text_center()
                                    .bg(p.primary)
                                    .text_color(p.primary_ink)
                                    .text_size(px(10.))
                                    .line_height(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(if count > 99 {
                                        "99+".to_string()
                                    } else {
                                        count.to_string()
                                    }),
                            )
                        },
                    )
                }),
            )
            .child(div().flex_1())
            .child(
                tool("console", Glyph::SquareTerminal, tr("Console", "控制台"))
                    .on_click(cx.listener(|this, _, w, cx| this.show_console(w, cx))),
            )
            .child(
                tool("log", Glyph::GitGraph, tr("Log  ⌘9", "提交记录  ⌘9"))
                    .on_click(cx.listener(|this, _, w, cx| this.show_log(w, cx))),
            )
            .into_any_element()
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

    pub fn title_actions(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tr = language(cx);
        let focus = self.focus.clone();
        let branch_width = (f32::from(window.viewport_size().width) - 685.).clamp(92., 224.);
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
        h_flex()
            .gap_1()
            .child(
                Button::new("branch")
                    .small()
                    .ghost()
                    .icon(icon(Glyph::GitBranch))
                    .tooltip(self.branch.clone())
                    .child(
                        label(self.branch.clone())
                            .max_w(px(branch_width))
                            .text_size(px(13.))
                            .font_weight(FontWeight::NORMAL),
                    )
                    .child(icon(Glyph::ChevronDown).size(px(12.)))
                    .on_click(
                        cx.listener(|this, _, w, cx| this.open_panel(Panel::Branches, w, cx)),
                    ),
            )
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
            .child(
                tool("pull", Glyph::ArrowDownLeft, tr("Pull  ⌘T", "拉取  ⌘T"))
                    .on_click(cx.listener(|this, _, w, cx| this.pull_form(None, w, cx))),
            )
            .child(
                tool("push", Glyph::ArrowUpRight, tr("Push  ⇧⌘K", "推送  ⇧⌘K"))
                    .on_click(cx.listener(|this, _, w, cx| this.push_form(w, cx))),
            )
            .child(
                tool("fetch", Glyph::CloudDownload, tr("Fetch", "获取")).on_click(cx.listener(
                    |this, _, w, cx| this.op("git fetch", Op::Fetch { remote: None }, w, cx),
                )),
            )
            .child(
                tool("refresh", Glyph::RefreshCw, tr("Refresh  ⌘R", "刷新  ⌘R"))
                    .on_click(cx.listener(|this, _, w, cx| this.refresh(true, w, cx))),
            )
            .child(
                Button::new("git-menu")
                    .ghost()
                    .small()
                    .label("Git")
                    .child(icon(Glyph::ChevronDown).size(px(13.)))
                    .dropdown_menu(move |menu, _, _| Self::operation_menu(menu, focus.clone(), tr)),
            )
            .into_any_element()
    }

    fn center(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = palette(cx);
        let wide = self.active_tab.is_some_and(|i| self.tabs[i].wide());
        let show_side = self.sidebar && !wide;
        let log_below = prefs(cx).bottom_log && self.active_tab.is_some() && !wide;
        let show_details = self.inspector
            && (self.active_tab.is_none() || log_below)
            && (window.viewport_size().width >= px(995.) || !show_side);
        let body = self.active_document(window, cx);
        let body = if log_below {
            v_resizable("bottom-log")
                .child(
                    resizable_panel()
                        .size_range(px(140.)..px(1800.))
                        .child(body),
                )
                .child(
                    resizable_panel()
                        .size(px(284.))
                        .size_range(px(110.)..px(1500.))
                        .child(self.log_view(window, cx)),
                )
                .into_any_element()
        } else {
            body
        };
        let content = v_flex()
            .size_full()
            .bg(p.surface)
            .rounded(px(8.))
            .overflow_hidden()
            .child(self.tab_bar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(body),
            );
        let mut group = h_resizable(("columns", (show_side as usize) * 2 + show_details as usize));
        if show_side {
            let side = div().size_full().pr(px(5.)).child(
                div()
                    .size_full()
                    .rounded(px(8.))
                    .overflow_hidden()
                    .child(self.sidebar_view(cx)),
            );
            group = group.child(
                resizable_panel()
                    .size(px(
                        (f32::from(window.viewport_size().width) * 0.30).clamp(290., 410.)
                    ))
                    .size_range(px(258.)..px(640.))
                    .child(side),
            );
        }
        group = group.child(
            resizable_panel()
                .size_range(px(if wide { 485. } else { 315. })..px(6000.))
                .child(content),
        );
        if show_details {
            group = group.child(
                resizable_panel()
                    .size(px(295.))
                    .size_range(px(190.)..px(710.))
                    .child(
                        div().size_full().pl(px(3.)).child(
                            div()
                                .size_full()
                                .rounded(px(8.))
                                .overflow_hidden()
                                .child(self.details_view(cx)),
                        ),
                    ),
            );
        }
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .pr_2()
            .child(group)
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
            let commits = self.log.rows().len();
            let files = self.data.status.files.len();
            let more = if self.log.page.as_ref().is_some_and(|p| !p.exhausted) {
                "+"
            } else {
                ""
            };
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
            .text_color(p.muted)
            .w_full()
            .gap_2()
            .px_3()
            .flex_shrink_0()
            .text_size(px(11.5))
            .child(icon(Glyph::GitBranch).size(px(13.)))
            .child(label(self.branch.clone()).max_w(px(220.)))
            .child(
                label(self.session.root().to_string_lossy().to_string())
                    .text_ellipsis_start()
                    .flex_1(),
            )
            .child(label(status))
            .into_any_element()
    }

    fn quick_actions(&self, w: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::component::command::{Command, CommandItem, CommandState};
        use gpui_kit::component::dialog::DialogEntrance;
        use std::{cell::Cell, rc::Rc};
        let tr = language(cx);
        let commands = git_actions(tr)
            .into_iter()
            .chain([
                MenuItem::action(tr("Log", "提交记录"), ShowLog),
                MenuItem::action(tr("Files", "文件"), BrowseFiles),
                MenuItem::action(tr("Worktrees", "工作树"), ShowWorktrees),
                MenuItem::action(tr("Stashes", "贮藏"), ShowStash),
                MenuItem::action(tr("Shelf", "搁置"), ShowShelves),
                MenuItem::action(tr("Console", "控制台"), ShowConsole),
            ])
            .filter_map(|item| match item {
                MenuItem::Action { name, action, .. } => Some((name, action)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let commands = Rc::new(commands);
        let state = cx.new(|cx| CommandState::new(w, cx));
        let initial = Cell::new(true);
        let focus = self.focus.clone();
        w.open_dialog(cx, move |dialog, w, cx| {
            if initial.replace(false) {
                state.focus_handle(cx).focus(w, cx);
            }
            let commands = commands.clone();
            let focus = focus.clone();
            let command = Command::new(&state)
                .bordered(false)
                .max_h(px(320.))
                .searchable(true)
                .placeholder(tr("Find a Git action", "查找 Git 操作"))
                .items(
                    commands
                        .iter()
                        .map(|(name, _)| CommandItem::new().label(name.clone())),
                )
                .on_confirm(move |index, w, cx| {
                    let action = commands[index.row].1.boxed_clone();
                    w.close_dialog(cx);
                    focus.focus(w, cx);
                    w.dispatch_action(action, cx);
                });
            dialog
                .title(tr("Git Operations", "Git 操作"))
                .w(px(495.))
                .centered()
                .entrance(DialogEntrance::Fade)
                .child(command)
        });
    }

    pub(super) fn selected_path(&self, cx: &App) -> Option<(String, Option<String>)> {
        if self.sidebar && self.panel == Panel::Files {
            let files = self.files.read(cx);
            if let Some(path) = files.selected_file() {
                return Some((path.to_string_lossy().into_owned(), files.revision.clone()));
            }
        }
        if let Some(tab) = self.active_tab.and_then(|i| self.tabs.get(i)) {
            match tab {
                Document::Edit { file, .. } => return Some((file.path.clone(), None)),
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
            .bg(p.chrome)
            .text_color(p.ink)
            .font_family(Region::Interface.font(cx))
            .track_focus(&self.focus)
            .key_context("Workbench")
            .on_action(cx.listener(|this, _: &Refresh, w, cx| this.refresh(true, w, cx)))
            .on_action(cx.listener(|this, _: &ShowLog, w, cx| this.show_log(w, cx)))
            .on_action(
                cx.listener(|this, _: &ShowChanges, w, cx| this.open_panel(Panel::Changes, w, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowBranches, w, cx| {
                    this.open_panel(Panel::Branches, w, cx)
                }),
            )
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
            .on_action(cx.listener(|this, _: &ShowConsole, w, cx| this.show_console(w, cx)))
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
            .on_action(cx.listener(|this, _: &BrowseFiles, w, cx| this.browse_files(None, w, cx)))
            .on_action(cx.listener(|this, _: &ComparePaths, w, cx| this.compare_paths(w, cx)))
            .on_action(cx.listener(|this, _: &OpenDiff, w, cx| this.open_selected_diff(w, cx)))
            .on_action(cx.listener(|this, _: &NextFile, w, cx| this.step_file(None, true, w, cx)))
            .on_action(
                cx.listener(|this, _: &PreviousFile, w, cx| this.step_file(None, false, w, cx)),
            )
            .on_action(cx.listener(|this, _: &SaveFile, w, cx| this.save_file(w, cx)))
            .on_action(cx.listener(|this, _: &ShowBlame, w, cx| {
                if let Some((path, oid)) = this.selected_path(cx) {
                    this.annotate(path, oid, w, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &ShowHistory, w, cx| {
                if let Some((path, _)) = this.selected_path(cx) {
                    this.file_history(path, w, cx)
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
                if this.sidebar && this.panel == Panel::Changes && this.changes_focus.is_focused(w)
                {
                    if this.show_filter {
                        this.file_filter.focus_handle(cx).focus(w, cx);
                    } else {
                        this.toggle_filter(w, cx);
                    }
                    return;
                }
                this.show_log(w, cx);
                this.log.search.focus_handle(cx).focus(w, cx);
                this.log
                    .search
                    .update(cx, |field, cx| field.select_all(w, cx));
            }))
            .on_action(cx.listener(|this, _: &CloseTab, w, cx| {
                if let Some(index) = this.active_tab {
                    this.close_tab(index, w, cx)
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
                    .pt(px(4.))
                    .child(self.rail(cx))
                    .child(self.center(window, cx)),
            )
            .child(self.status_bar(cx))
    }
}
