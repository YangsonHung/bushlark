use std::path::Path;

use gpui_kit::component::{Disableable, Selectable, Sizable, h_flex, menu::DropdownMenu, v_flex};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{
    CompactPane, Panel, Workbench,
    rail::{Slot, Tool},
    terminal::Terminal,
};
use crate::settings::language;
use crate::ui::{
    copy_text,
    form::Form,
    label, menu_item,
    theme::{Region, palette},
    tool,
};

#[derive(Default)]
pub(super) struct TerminalTabs {
    tabs: Vec<Entity<Terminal>>,
    active: usize,
}

impl Workbench {
    pub(super) fn tool_visible(&self, tool: Tool, window: &Window) -> bool {
        self.rail.active(Slot::Bottom) == Some(tool)
            || (self.has_side(window) && self.rail.side_tools(window).contains(&Some(tool)))
    }

    pub(super) fn rail_changed(&mut self, cx: &mut Context<Self>) {
        self.compact_pane = CompactPane::Tools;
        if self.rail.is_open(Tool::Terminal) && self.terminals.tabs.is_empty() {
            self.rail.hide(Tool::Terminal);
        }
        cx.notify();
    }

    pub(super) fn toggle_tool(&mut self, tool: Tool, w: &mut Window, cx: &mut Context<Self>) {
        if self.tool_visible(tool, w)
            && !(tool == Tool::Commit && matches!(self.panel, Panel::Worktrees | Panel::Remotes))
        {
            self.hide_tool(tool, w, cx);
            return;
        }
        match tool {
            Tool::Commit => self.open_panel(Panel::Changes, w, cx),
            Tool::Project => self.show_project(w, cx),
            Tool::Terminal => self.show_terminal(w, cx),
            Tool::Git => self.show_console(w, cx),
        }
    }

    pub(super) fn show_tool(&mut self, tool: Tool, w: &mut Window, cx: &mut Context<Self>) {
        self.rail.show(tool);
        if self.rail.slot(tool) != Slot::Bottom {
            self.compact_pane = CompactPane::Tools;
            if self.wide_document() {
                self.show_log(w, cx);
            }
            if self.work_width(w) < px(720.) {
                self.notifications_open = false;
            }
        }
        self.focus.focus(w, cx);
        cx.notify();
    }

    pub(super) fn hide_tool(&mut self, tool: Tool, w: &mut Window, cx: &mut Context<Self>) {
        self.rail.hide(tool);
        self.focus.focus(w, cx);
        cx.notify();
    }

    pub(super) fn show_bookmarks(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_log(w, cx);
        self.log.bookmarks_only = true;
        self.load_log(false, w, cx);
    }

    pub(super) fn show_console(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_tool(Tool::Git, w, cx);
        self.console_scroll.scroll_to_bottom();
    }

    pub fn has_terminals(&self, cx: &App) -> bool {
        self.terminals
            .tabs
            .iter()
            .any(|term| term.read(cx).running())
    }

    pub(super) fn terminal_focused(&self, w: &Window, cx: &App) -> bool {
        self.tool_visible(Tool::Terminal, w)
            && self
                .terminals
                .tabs
                .get(self.terminals.active)
                .is_some_and(|term| term.focus_handle(cx).contains_focused(w, cx))
    }

    pub(super) fn show_terminal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.terminals.tabs.is_empty() {
            self.new_terminal(None, w, cx);
        } else {
            self.select_terminal(self.terminals.active, w, cx);
        }
    }

    pub(super) fn new_terminal(
        &mut self,
        shell: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_terminal(shell, None, w, cx);
    }

    fn start_terminal(
        &mut self,
        shell: Option<&str>,
        command: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.new(|cx| Terminal::new(self.session.root(), shell, command, w, cx));
        self.terminals.tabs.push(view);
        self.select_terminal(self.terminals.tabs.len() - 1, w, cx);
    }

    pub(super) fn run_command(&self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = language(cx);
        let owner = cx.weak_entity();
        Form::new(tr("Run Command…", "运行命令…"), tr("Run", "运行"))
            .note(self.session.root().display().to_string())
            .field(tr("Command", "命令"), "")
            .open(w, cx, move |values, w, cx| {
                let command = values.fields.into_iter().next().unwrap();
                if command.is_empty() {
                    return false;
                }
                let _ = owner.update(cx, |this, cx| {
                    this.start_terminal(None, Some(command), w, cx)
                });
                true
            });
    }

    fn select_terminal(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.show_tool(Tool::Terminal, w, cx);
        self.terminals.active = index;
        self.terminals.tabs[index].focus_handle(cx).focus(w, cx);
    }

    pub(super) fn close_focused_terminal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.terminals.tabs.is_empty() {
            self.request_close_terminal(self.terminals.active, w, cx);
        }
    }

    fn request_close_terminal(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let view = &self.terminals.tabs[index];
        if !view.read(cx).running() {
            self.remove_terminal(index, w, cx);
            return;
        }
        let id = view.entity_id();
        let tr = language(cx);
        let owner = cx.weak_entity();
        Form::new(
            tr("End this terminal session?", "结束此终端会话？"),
            tr("End Session", "结束会话"),
        )
        .note(tr(
            "Processes running in this terminal will stop.",
            "此终端中运行的进程将停止。",
        ))
        .danger()
        .open(w, cx, move |_, w, cx| {
            let _ = owner.update(cx, |this, cx| {
                if let Some(i) = this
                    .terminals
                    .tabs
                    .iter()
                    .position(|term| term.entity_id() == id)
                {
                    this.remove_terminal(i, w, cx);
                }
            });
            true
        });
    }

    fn remove_terminal(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let tabs = &mut self.terminals;
        tabs.tabs.remove(index);
        if tabs.tabs.is_empty() {
            self.hide_tool(Tool::Terminal, w, cx);
        } else {
            if index < tabs.active || tabs.active == tabs.tabs.len() {
                tabs.active -= 1;
            }
            let active = tabs.active;
            self.select_terminal(active, w, cx);
        }
    }

    pub(super) fn terminal_panel(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let owner = cx.weak_entity();
        let sessions = h_flex()
            .id("terminal-tabs")
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .gap_1()
            .children(self.terminals.tabs.iter().enumerate().map(|(i, _)| {
                let active = self.terminals.active == i;
                let local = tr("Local", "本地");
                let name = if i == 0 {
                    local.to_owned()
                } else {
                    format!("{local} {}", i + 1)
                };
                h_flex()
                    .id(("terminal-tab", i))
                    .role(Role::Tab)
                    .aria_selected(active)
                    .aria_label(name.clone())
                    .h(px(28.))
                    .gap(px(5.))
                    .pl_2()
                    .pr_1()
                    .rounded(px(5.))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .border_1()
                    .border_color(transparent_black())
                    .when_else(
                        active,
                        |el| el.bg(p.accent_light).border_color(p.accent.opacity(0.38)),
                        |el| el.hover(|el| el.bg(p.hover)),
                    )
                    .child(label(name))
                    .child(
                        tool(
                            ("close-terminal", i),
                            Glyph::X,
                            tr("Close Session", "关闭会话"),
                        )
                        .xsmall()
                        .on_click(cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.request_close_terminal(i, w, cx)
                        })),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| this.select_terminal(i, w, cx)))
                    .test_support()
            }))
            .child(
                tool("new-terminal", Glyph::Plus, tr("New Terminal", "新建终端"))
                    .with_size(px(24.))
                    .on_click(cx.listener(|this, _, w, cx| this.new_terminal(None, w, cx))),
            )
            .child(
                tool(
                    "terminal-shells",
                    Glyph::ChevronDown,
                    tr("New Session With…", "选择 Shell 新建会话…"),
                )
                .with_size(px(21.))
                .dropdown_menu(move |mut menu, _, _| {
                    for shell in ["/bin/zsh", "/bin/bash", "/bin/sh"] {
                        if Path::new(shell).exists() {
                            menu = menu.item(menu_item(&owner, shell, move |this, w, cx| {
                                this.new_terminal(Some(shell), w, cx)
                            }));
                        }
                    }
                    menu
                }),
            );
        let owner = cx.weak_entity();
        let options = tool(
            "terminal-options",
            Glyph::EllipsisVertical,
            tr("Terminal Options", "终端选项"),
        )
        .with_size(px(22.))
        .dropdown_menu(move |menu, _, _| {
            menu.item(menu_item(
                &owner,
                tr("Clear Terminal", "清空终端"),
                |this, w, cx| {
                    let term = &this.terminals.tabs[this.terminals.active];
                    term.update(cx, |term, cx| term.clear(cx));
                    term.focus_handle(cx).focus(w, cx);
                },
            ))
            .item(menu_item(
                &owner,
                tr("Close Session", "关闭会话"),
                |this, w, cx| this.close_focused_terminal(w, cx),
            ))
        });
        let header = h_flex()
            .h(px(40.))
            .px_3()
            .gap_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(p.line)
            .child(
                label(tr("Terminal", "终端"))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex_shrink_0(),
            )
            .child(sessions)
            .child(options)
            .child(
                tool(
                    "hide-terminal",
                    Glyph::Minus,
                    tr("Hide Terminal", "隐藏终端"),
                )
                .on_click(cx.listener(|this, _, w, cx| this.hide_tool(Tool::Terminal, w, cx))),
            );
        let view = self.terminals.tabs[self.terminals.active].clone();
        v_flex()
            .id("terminal-panel")
            .size_full()
            .child(header)
            .child(div().flex_1().min_h_0().p_2().child(view))
            .test_support()
            .into_any_element()
    }

    pub(super) fn console_panel(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let wrap = self.wrap_console;
        let owner = cx.weak_entity();
        let bar = h_flex()
            .h(px(40.))
            .px_3()
            .gap_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(p.line)
            .child(label("Git").font_weight(FontWeight::SEMIBOLD))
            .child(
                label(tr("Console", "控制台"))
                    .h(px(27.))
                    .px_2()
                    .rounded(px(5.))
                    .line_height(px(25.))
                    .bg(p.accent_light),
            )
            .child(div().flex_1())
            .child(
                tool(
                    "copy-console",
                    Glyph::Copy,
                    tr("Copy Console", "复制控制台内容"),
                )
                .disabled(self.console.is_empty())
                .on_click(cx.listener(|this, _, _, cx| copy_text(this.console.join("\n"), cx))),
            )
            .child(
                tool(
                    "console-options",
                    Glyph::EllipsisVertical,
                    tr("Console Options", "控制台选项"),
                )
                .dropdown_menu(move |menu, _, _| {
                    menu.item(
                        menu_item(&owner, tr("Soft Wrap", "自动换行"), |this, _, cx| {
                            this.wrap_console = !this.wrap_console;
                            cx.notify();
                        })
                        .checked(wrap),
                    )
                }),
            )
            .child(
                tool("hide-console", Glyph::Minus, tr("Hide Git", "隐藏 Git"))
                    .on_click(cx.listener(|this, _, w, cx| this.hide_tool(Tool::Git, w, cx))),
            );
        let actions = v_flex()
            .h_full()
            .gap_1()
            .p_1()
            .flex_shrink_0()
            .border_r_1()
            .border_color(p.line)
            .child(
                tool(
                    "wrap-console",
                    Glyph::CornerDownLeft,
                    tr("Soft Wrap", "自动换行"),
                )
                .selected(wrap)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.wrap_console = !this.wrap_console;
                    cx.notify();
                })),
            )
            .child(
                tool(
                    "scroll-console",
                    Glyph::ArrowDownToLine,
                    tr("Scroll to End", "滚动到底部"),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.console_scroll.scroll_to_bottom();
                    cx.notify();
                })),
            )
            .child(
                tool("clear-console", Glyph::Eraser, tr("Clear All", "全部清空"))
                    .disabled(self.console.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.console.clear();
                        this.activity_from = 0;
                        cx.notify();
                    })),
            );
        let output = v_flex()
            .id("console-output")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .when(!wrap, |el| el.overflow_x_scroll().whitespace_nowrap())
            .track_scroll(&self.console_scroll)
            .p_3()
            .gap_1()
            .text_size(px(12.))
            .font_family(Region::Diff.font(cx))
            .children(
                self.console
                    .iter()
                    .map(|entry| div().flex_shrink_0().child(entry.clone())),
            );
        v_flex()
            .id("git-console")
            .size_full()
            .child(bar)
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .child(actions)
                    .child(output),
            )
            .test_support()
            .into_any_element()
    }

    pub(super) fn activity_rail(&self, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        v_flex()
            .w(px(40.))
            .h_full()
            .items_center()
            .flex_shrink_0()
            .pt_1()
            .child(
                tool("notifications", Glyph::Bell, tr("Notifications", "通知"))
                    .with_size(px(26.))
                    .size(px(30.))
                    .selected(self.notifications_open)
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.notifications_open = !this.notifications_open;
                        this.focus.focus(w, cx);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    pub(super) fn notifications(&self, cx: &Context<Self>) -> AnyElement {
        let p = palette(cx);
        let tr = language(cx);
        let header = h_flex()
            .h(px(40.))
            .gap_1()
            .px_2()
            .border_b_1()
            .border_color(p.line)
            .flex_shrink_0()
            .child(
                label(tr("Notifications", "通知"))
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                tool(
                    "activity-console",
                    Glyph::SquareTerminal,
                    tr("Open Git Console", "打开 Git 控制台"),
                )
                .on_click(cx.listener(|this, _, w, cx| this.show_console(w, cx))),
            )
            .child(
                tool(
                    "clear-activity",
                    Glyph::ListX,
                    tr("Clear Notifications", "清空通知"),
                )
                .disabled(self.console.len() <= self.activity_from)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.activity_from = this.console.len();
                    cx.notify();
                })),
            )
            .child(
                tool(
                    "hide-activity",
                    Glyph::Minus,
                    tr("Hide Notifications", "隐藏通知"),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.notifications_open = false;
                    cx.notify();
                })),
            );
        let entries = self.console.iter().skip(self.activity_from).rev();
        let body = v_flex()
            .id("activity-events")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when(entries.len() == 0, |el| {
                el.justify_center()
                    .items_center()
                    .text_color(p.muted)
                    .child(tr("No notifications", "暂无通知"))
            })
            .children(entries.map(|event| {
                div()
                    .border_b_1()
                    .border_color(p.line)
                    .p_3()
                    .flex_shrink_0()
                    .child(event.clone())
            }));
        v_flex()
            .id("git-activity")
            .size_full()
            .bg(p.surface)
            .rounded(px(9.))
            .overflow_hidden()
            .child(header)
            .child(body)
            .test_support()
            .into_any_element()
    }
}
