use bushlark_core::{RebaseEntry, RebasePlan, TodoAction};
use gpui_kit::{
    assets::IconName as Glyph,
    component::{
        Disableable, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{InputEvent, Textarea, TextareaState},
        menu::{DropdownMenu, PopupMenuItem},
        scroll::Scrollbar,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};

use crate::settings::{Translate, language};
use crate::ui::{
    icon, key_label, label, short_oid,
    theme::{Region, palette},
    tool,
};

pub enum RebaseEvent {
    Run(RebasePlan),
    Cancel,
}

const ACTIONS: [(TodoAction, &str); 6] = [
    (TodoAction::Pick, "p"),
    (TodoAction::Reword, "r"),
    (TodoAction::Edit, "e"),
    (TodoAction::Squash, "s"),
    (TodoAction::Fixup, "f"),
    (TodoAction::Drop, "d"),
];

fn action_name(action: TodoAction, tr: Translate) -> &'static str {
    match action {
        TodoAction::Pick => tr("Pick", "保留"),
        TodoAction::Reword => tr("Reword", "改写说明"),
        TodoAction::Edit => tr("Edit", "暂停编辑"),
        TodoAction::Squash => tr("Squash", "压缩"),
        TodoAction::Fixup => tr("Fixup", "修补"),
        TodoAction::Drop => tr("Drop", "丢弃"),
    }
}

#[derive(Clone)]
struct DraggedCommit {
    editor: EntityId,
    row: usize,
    summary: SharedString,
}

impl Render for DraggedCommit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        label(self.summary.clone())
            .max_w(px(380.))
            .px_3()
            .py_1()
            .bg(p.paper)
            .text_color(p.ink)
            .border_1()
            .border_color(p.accent)
            .rounded_md()
            .shadow_md()
    }
}

enum Undo {
    Change(usize, RebaseEntry),
    Move { from: usize, to: usize },
    Reset(usize, Vec<RebaseEntry>),
}

pub struct RebaseEditor {
    plan: RebasePlan,
    original: Vec<RebaseEntry>,
    selected: usize,
    history: Vec<Undo>,
    editing_message: bool,
    message: Entity<TextareaState>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<RebaseEvent> for RebaseEditor {}

impl RebaseEditor {
    pub fn new(plan: RebasePlan, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = plan
            .entries
            .first()
            .map(|entry| entry.message.clone())
            .unwrap_or_default();
        let message = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
        cx.subscribe(&message, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.save_message(cx);
            }
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            original: plan.entries.clone(),
            plan,
            selected: 0,
            history: Vec::new(),
            editing_message: false,
            message,
            focus,
            scroll: UniformListScrollHandle::default(),
        }
    }

    fn save_message(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.plan.entries.get_mut(self.selected) else {
            return;
        };
        let value = self.message.read(cx).value();
        if !matches!(entry.action, TodoAction::Pick | TodoAction::Reword)
            || entry.message == value.as_ref()
        {
            return;
        }
        if !self.editing_message {
            self.history
                .push(Undo::Change(self.selected, entry.clone()));
            self.editing_message = true;
        }
        entry.message = value.to_string();
        entry.action = TodoAction::Reword;
        cx.notify();
    }

    fn select(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = row;
        self.editing_message = false;
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        let text = self.plan.entries[row].message.clone();
        self.message
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn change(
        &mut self,
        row: usize,
        action: TodoAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entry = &mut self.plan.entries[row];
        if entry.action != action {
            self.history.push(Undo::Change(row, entry.clone()));
            if entry.action == TodoAction::Reword
                && let Some(old) = self.original.iter().find(|old| old.oid == entry.oid)
            {
                entry.message.clone_from(&old.message);
            }
            entry.action = action;
        }
        self.select(row, window, cx);
        if action == TodoAction::Reword {
            self.message.focus_handle(cx).focus(window, cx);
        }
    }

    fn reorder(&mut self, from: usize, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if from == to || to >= self.plan.entries.len() {
            return;
        }
        self.history.push(Undo::Move { from, to });
        let item = self.plan.entries.remove(from);
        self.plan.entries.insert(to, item);
        self.select(to, window, cx);
    }

    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(previous) = self.history.pop() else {
            return;
        };
        let row = match previous {
            Undo::Change(row, entry) => {
                self.plan.entries[row] = entry;
                row
            }
            Undo::Move { from, to } => {
                let item = self.plan.entries.remove(to);
                self.plan.entries.insert(from, item);
                from
            }
            Undo::Reset(row, entries) => {
                self.plan.entries = entries;
                row
            }
        };
        self.select(row, window, cx);
    }

    fn problem(&self, tr: Translate) -> Option<String> {
        if self.plan.entries.is_empty() {
            return Some(tr("No commits", "没有提交").into());
        }
        let mut retained = false;
        for (row, entry) in self.plan.entries.iter().enumerate() {
            let reason = match entry.action {
                TodoAction::Drop => continue,
                TodoAction::Squash | TodoAction::Fixup if !retained => Some(tr(
                    "No previous commit to combine with",
                    "没有可合并的前一条提交",
                )),
                TodoAction::Reword
                    if entry.message.trim().is_empty() || entry.message.contains('\0') =>
                {
                    Some(tr("Enter a valid commit message", "请输入有效的提交说明"))
                }
                _ => None,
            };
            if let Some(reason) = reason {
                return Some(format!("#{}  {reason}", row + 1));
            }
            retained = true;
        }
        (!retained && self.plan.includes_root())
            .then(|| tr("Keep at least one commit", "请至少保留一条提交").to_owned())
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        self.save_message(cx);
        if self.problem(language(cx)).is_none() {
            cx.emit(RebaseEvent::Run(self.plan.clone()));
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let mods = key.modifiers;
        if key.key == "escape" && self.message.focus_handle(cx).is_focused(window) {
            self.focus.focus(window, cx);
        } else if mods.platform && !mods.alt && !mods.control && !mods.shift && key.key == "enter" {
            self.run(cx);
        } else if !self.focus.is_focused(window)
            || self.plan.entries.is_empty()
            || mods.control
            || mods.shift
        {
            return;
        } else if mods.platform && key.key == "z" {
            self.undo(window, cx);
        } else if mods.platform {
            return;
        } else if matches!(key.key.as_str(), "up" | "down") {
            let next = if key.key == "up" {
                self.selected.saturating_sub(1)
            } else {
                (self.selected + 1).min(self.plan.entries.len() - 1)
            };
            if mods.alt {
                self.reorder(self.selected, next, window, cx);
            } else {
                self.select(next, window, cx);
            }
        } else if mods.alt {
            return;
        } else if key.key == "enter" {
            self.change(self.selected, TodoAction::Reword, window, cx);
        } else if let Some((action, _)) = ACTIONS.iter().find(|(_, shortcut)| *shortcut == key.key)
        {
            self.change(self.selected, *action, window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn row(&self, row: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = palette(cx);
        let tr = language(cx);
        let entry = &self.plan.entries[row];
        let current = entry.action;
        let summary: SharedString = entry
            .message
            .lines()
            .next()
            .unwrap_or_default()
            .replace(char::is_control, " ")
            .into();
        let owner = cx.weak_entity();
        let action = Button::new(("rebase-action", row))
            .small()
            .ghost()
            .w(px(104.))
            .label(action_name(current, tr))
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for (action, shortcut) in ACTIONS {
                    let owner = owner.clone();
                    let title = action_name(action, tr);
                    menu = menu.item(
                        PopupMenuItem::element(move |_, cx| {
                            h_flex()
                                .w(px(112.))
                                .justify_between()
                                .child(label(title).when(action == TodoAction::Drop, |text| {
                                    text.text_color(p.danger)
                                }))
                                .child(key_label(shortcut.to_uppercase(), cx))
                        })
                        .accessibility_label(title)
                        .on_click(move |_, window, cx| {
                            let _ =
                                owner.update(cx, |this, cx| this.change(row, action, window, cx));
                        })
                        .checked(current == action),
                    );
                }
                menu
            });
        let editor = cx.entity_id();
        let drag = DraggedCommit {
            editor,
            row,
            summary: summary.clone(),
        };
        h_flex()
            .id(("rebase-row", row))
            .w_full()
            .h(px(36.))
            .gap_2()
            .px_2()
            .border_l_2()
            .border_color(transparent_black())
            .when_else(
                self.selected == row,
                |el| el.bg(p.accent_light).border_color(p.accent),
                |el| el.hover(|style| style.bg(p.hover)),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.select(row, window, cx)))
            .drag_over::<DraggedCommit>(move |style, drag, _, _| {
                if drag.editor != editor || drag.row == row {
                    return style;
                }
                let style = style.border_color(p.accent);
                if drag.row < row {
                    style.border_b_2()
                } else {
                    style.border_t_2()
                }
            })
            .on_drop(cx.listener(move |this, drag: &DraggedCommit, window, cx| {
                if drag.editor == editor {
                    this.reorder(drag.row, row, window, cx);
                }
            }))
            .child(
                div()
                    .id(("rebase-grip", row))
                    .flex()
                    .cursor_grab()
                    .text_color(p.muted)
                    .child(icon(Glyph::GripVertical))
                    .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone())),
            )
            .child(
                key_label((row + 1).to_string(), cx)
                    .w(px(32.))
                    .text_right()
                    .flex_shrink_0(),
            )
            .child(action)
            .child(
                key_label(short_oid(&entry.oid).to_owned(), cx)
                    .font_family(Region::Diff.font(cx))
                    .flex_shrink_0(),
            )
            .child(
                label(summary)
                    .flex_1()
                    .when(current == TodoAction::Drop, |text| {
                        text.line_through().text_color(p.danger)
                    }),
            )
    }
}

impl Render for RebaseEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let tr = language(cx);
        let count = self.plan.entries.len();
        let selected = self.selected;
        let owner = cx.entity();
        let issue = self.problem(tr);
        let changed = self
            .plan
            .entries
            .iter()
            .zip(&self.original)
            .any(|(current, original)| {
                current.oid != original.oid
                    || current.action != original.action
                    || current.message != original.message
            });
        let can_edit = self
            .plan
            .entries
            .get(selected)
            .is_some_and(|e| matches!(e.action, TodoAction::Pick | TodoAction::Reword));
        let toolbar = h_flex()
            .px_3()
            .gap_1()
            .h(px(42.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(p.line)
            .child(icon(Glyph::GitPullRequestArrow))
            .child(label(tr("Interactive rebase", "交互式变基")).font_weight(FontWeight::SEMIBOLD))
            .child(key_label(count.to_string(), cx))
            .child(div().flex_1())
            .child(
                tool("rebase-up", Glyph::ArrowUp, tr("Move up  ⌥↑", "上移  ⌥↑"))
                    .disabled(selected == 0)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.reorder(selected, selected.saturating_sub(1), window, cx)
                    })),
            )
            .child(
                tool(
                    "rebase-down",
                    Glyph::ArrowDown,
                    tr("Move down  ⌥↓", "下移  ⌥↓"),
                )
                .disabled(selected + 1 >= count)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.reorder(selected, selected + 1, window, cx)
                })),
            )
            .child(div().mx_1().w_px().h(px(16.)).bg(p.line))
            .child(
                tool("rebase-undo", Glyph::Undo, tr("Undo  ⌘Z", "撤销  ⌘Z"))
                    .disabled(self.history.is_empty())
                    .on_click(cx.listener(|this, _, window, cx| this.undo(window, cx))),
            )
            .child(
                tool(
                    "rebase-reset",
                    Glyph::RotateCcw,
                    tr("Reset plan", "重置变基计划"),
                )
                .disabled(!changed)
                .on_click(cx.listener(|this, _, window, cx| {
                    let replaced = std::mem::replace(&mut this.plan.entries, this.original.clone());
                    this.history.push(Undo::Reset(this.selected, replaced));
                    this.select(0, window, cx);
                })),
            );
        let list = uniform_list("rebase-list", count, move |range, _, cx| {
            owner.update(cx, |this, cx| {
                range.map(|row| this.row(row, cx)).collect::<Vec<_>>()
            })
        })
        .track_scroll(&self.scroll)
        .size_full();
        let list = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(list)
            .child(Scrollbar::vertical(&self.scroll).viewport_from_layout());
        let message = tr("Commit message", "提交说明");
        let footer = v_flex()
            .px_3()
            .py_2()
            .gap_2()
            .flex_shrink_0()
            .border_t_1()
            .border_color(p.line)
            .child(key_label(message, cx))
            .child(
                Textarea::new(&self.message)
                    .accessibility_id("rebase-message")
                    .aria_label(message)
                    .small()
                    .h(px(88.))
                    .readonly(!can_edit),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_color(p.danger)
                            .text_size(px(12.))
                            .children(issue.clone()),
                    )
                    .child(
                        Button::new("rebase-cancel")
                            .small()
                            .label(tr("Cancel", "取消"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(RebaseEvent::Cancel))),
                    )
                    .child(
                        Button::new("rebase-run")
                            .small()
                            .primary()
                            .label(tr("Start rebase", "开始变基"))
                            .disabled(issue.is_some())
                            .on_click(cx.listener(|this, _, _, cx| this.run(cx))),
                    ),
            );
        v_flex()
            .size_full()
            .min_h_0()
            .bg(p.surface)
            .text_color(p.ink)
            .text_size(px(13.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(toolbar)
            .child(list)
            .child(footer)
    }
}
