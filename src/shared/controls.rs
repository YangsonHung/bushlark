use std::{cell::Cell, rc::Rc};

use gpui_kit::component::{
    Icon, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    dialog::{DialogEntrance, DialogFooter},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
    notification::Notification,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{Settings, language, palette};

pub fn icon(name: Glyph) -> Icon {
    Icon::new(name).size(px(16.))
}

pub fn tool(id: impl Into<ElementId>, name: Glyph, help: impl Into<SharedString>) -> Button {
    Button::new(id)
        .small()
        .ghost()
        .icon(icon(name))
        .tooltip(help)
}

pub fn label(text: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(text.into())
}

pub fn key_label(text: impl Into<SharedString>, cx: &App) -> Div {
    label(text).text_size(px(12.)).text_color(palette(cx).muted)
}

pub fn copy_text(text: impl Into<String>, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
}

pub fn save_settings(window: &mut Window, cx: &mut App) {
    if let Err(error) = cx.global::<Settings>().save() {
        window.push_notification(Notification::error(error.to_string()), cx);
    }
}

pub fn menu_item<T: 'static>(
    owner: &WeakEntity<T>,
    label: impl Into<SharedString>,
    run: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> PopupMenuItem {
    let owner = owner.clone();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        let _ = owner.update(cx, |this, cx| run(this, window, cx));
    })
}

pub fn short_oid(oid: &str) -> &str {
    oid.get(..8).unwrap_or(oid)
}

pub fn timestamp(seconds: i64) -> String {
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|value| {
            value
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

pub fn head_label(head: &bushlark_core::HeadState) -> String {
    use bushlark_core::HeadState::*;
    match head {
        Attached { branch, .. } | Unborn { branch } => branch.clone(),
        Detached { oid } => format!("HEAD {}", short_oid(oid)),
    }
}

pub struct Form {
    title: SharedString,
    submit: SharedString,
    note: Option<SharedString>,
    preview: Option<AnyView>,
    fields: Vec<(SharedString, String)>,
    choices: Vec<(SharedString, Vec<SharedString>, usize)>,
    checks: Vec<(SharedString, bool)>,
    danger: bool,
}

pub struct Answers {
    pub fields: Vec<String>,
    pub choices: Vec<usize>,
    pub checks: Vec<bool>,
}

type CheckOption = (SharedString, Rc<Cell<bool>>);

struct OptionList {
    items: Vec<CheckOption>,
    filter: Entity<InputState>,
    visible: Vec<usize>,
    scroll: UniformListScrollHandle,
}

impl OptionList {
    fn new(items: Vec<CheckOption>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let tr = language(cx);
        let filter = cx.new(|cx| InputState::new(w, cx).placeholder(tr("Filter", "筛选")));
        cx.subscribe(&filter, |this, input, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let query = input.read(cx).value().to_lowercase();
            this.visible = this
                .items
                .iter()
                .enumerate()
                .filter(|(_, (name, _))| name.to_lowercase().contains(&query))
                .map(|(i, _)| i)
                .collect();
            this.scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        })
        .detach();
        let scroll = UniformListScrollHandle::new();
        if let Some(index) = items.iter().position(|(_, flag)| flag.get()) {
            scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        }
        let visible = (0..items.len()).collect();
        Self {
            items,
            filter,
            visible,
            scroll,
        }
    }
}

impl Render for OptionList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = language(cx);
        let owner = cx.weak_entity();
        let selected = self.items.iter().filter(|(_, flag)| flag.get()).count();
        let matches = self
            .visible
            .iter()
            .filter(|&&i| self.items[i].1.get())
            .count();
        let list = uniform_list("form-options", self.visible.len(), move |range, _, cx| {
            owner
                .update(cx, |this, cx| {
                    range
                        .map(|row| {
                            let index = this.visible[row];
                            let (title, value) = &this.items[index];
                            let flag = value.clone();
                            h_flex()
                                .gap_1()
                                .w_full()
                                .h(px(26.))
                                .child(
                                    Checkbox::new(("check", index))
                                        .checked(flag.get())
                                        .small()
                                        .accessibility_label(title.clone())
                                        .on_change(cx.listener(move |_, value, _, cx| {
                                            flag.set(*value);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    label(title.clone())
                                        .flex_1()
                                        .text_ellipsis_start()
                                        .id(("option", index))
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let flag = &this.items[index].1;
                                            flag.set(!flag.get());
                                            cx.notify();
                                        })),
                                )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
        .track_scroll(&self.scroll)
        .h(px(210.))
        .w_full();
        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Checkbox::new("select-filtered")
                            .small()
                            .accessibility_label(tr("Select matching items", "选择所有匹配项"))
                            .checked(matches > 0 && matches == self.visible.len())
                            .indeterminate(matches > 0 && matches < self.visible.len())
                            .on_change(cx.listener(|this, checked, _, cx| {
                                for &index in &this.visible {
                                    this.items[index].1.set(*checked);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Input::new(&self.filter)
                            .id("filter-options")
                            .small()
                            .cleanable(true),
                    )
                    .child(key_label(
                        format!("{} {selected}/{}", tr("Selected", "已选"), self.items.len()),
                        cx,
                    )),
            )
            .child(list)
    }
}

impl Form {
    pub fn new(title: impl Into<SharedString>, submit: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            submit: submit.into(),
            note: None,
            preview: None,
            fields: vec![],
            choices: vec![],
            checks: vec![],
            danger: false,
        }
    }

    pub fn note(mut self, message: impl Into<SharedString>) -> Self {
        self.note = Some(message.into());
        self
    }

    pub fn preview(mut self, view: impl Into<AnyView>) -> Self {
        self.preview = Some(view.into());
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn field(mut self, title: impl Into<SharedString>, value: impl Into<String>) -> Self {
        self.fields.push((title.into(), value.into()));
        self
    }

    pub fn choice(
        mut self,
        label: impl Into<SharedString>,
        items: impl IntoIterator<Item = impl Into<SharedString>>,
        initial: usize,
    ) -> Self {
        self.choices.push((
            label.into(),
            items.into_iter().map(Into::into).collect(),
            initial,
        ));
        self
    }

    pub fn check(mut self, label: impl Into<SharedString>, checked: bool) -> Self {
        self.checks.push((label.into(), checked));
        self
    }

    pub fn open(
        self,
        window: &mut Window,
        cx: &mut App,
        accept: impl Fn(Answers, &mut Window, &mut App) -> bool + 'static,
    ) {
        let tr = language(cx);
        let fields = self
            .fields
            .into_iter()
            .map(|(title, value)| {
                (
                    title,
                    cx.new(|cx| InputState::new(window, cx).default_value(value)),
                )
            })
            .collect::<Vec<_>>();
        let checks = self
            .checks
            .into_iter()
            .map(|(title, value)| (title, Rc::new(Cell::new(value))))
            .collect::<Vec<_>>();
        let choices = self
            .choices
            .into_iter()
            .map(|(title, items, initial)| (title, items, Rc::new(Cell::new(initial))))
            .collect::<Vec<_>>();
        let inputs = fields
            .iter()
            .map(|(_, input)| input.clone())
            .collect::<Vec<_>>();
        let selected = choices
            .iter()
            .map(|(_, _, choice)| choice.clone())
            .collect::<Vec<_>>();
        let flags = checks
            .iter()
            .map(|(_, flag)| flag.clone())
            .collect::<Vec<_>>();
        let (checks, options) = if checks.len() > 8 {
            (
                Vec::new(),
                Some(cx.new(|cx| OptionList::new(checks, window, cx))),
            )
        } else {
            (checks, None)
        };
        let confirm = Rc::new(move |window: &mut Window, cx: &mut App| {
            let values = Answers {
                fields: inputs
                    .iter()
                    .map(|field| field.read(cx).value().trim().to_owned())
                    .collect(),
                choices: selected.iter().map(|value| value.get()).collect(),
                checks: flags.iter().map(|flag| flag.get()).collect(),
            };
            accept(values, window, cx)
        });
        let first = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false)
                && let Some((_, input)) = fields.first()
            {
                input.focus_handle(cx).focus(window, cx);
            }
            let mut content = v_flex().gap_3().text_size(px(13.));
            if let Some(message) = self.note.clone() {
                content = content.child(
                    div()
                        .id("prompt-description")
                        .max_h(px(180.))
                        .overflow_y_scroll()
                        .child(message),
                );
            }
            if let Some(preview) = &self.preview {
                content = content.child(preview.clone());
            }
            for (i, (title, field)) in fields.iter().enumerate() {
                content = content.child(
                    v_flex().gap_1().child(key_label(title.clone(), cx)).child(
                        Input::new(field)
                            .id(("form-field", i))
                            .aria_label(title.clone())
                            .small(),
                    ),
                );
            }
            for (i, (title, items, choice)) in choices.iter().enumerate() {
                let items = items.clone();
                let selected = choice.clone();
                let button = Button::new(("choice", i))
                    .small()
                    .label(items[choice.get()].clone())
                    .icon(icon(Glyph::ChevronDown));
                content = content.child(h_flex().justify_between().child(title.clone()).child(
                    button.dropdown_menu(move |mut menu, _, _| {
                        for (idx, text) in items.iter().enumerate() {
                            let selected = selected.clone();
                            menu = menu.item(
                                PopupMenuItem::new(text.clone())
                                    .checked(idx == selected.get())
                                    .on_click(move |_, window, _| {
                                        selected.set(idx);
                                        window.refresh();
                                    }),
                            );
                        }
                        menu
                    }),
                ));
            }
            for (i, (title, flag)) in checks.iter().enumerate() {
                let flag = flag.clone();
                content = content.child(
                    Checkbox::new(("check", i))
                        .small()
                        .checked(flag.get())
                        .label(title.clone())
                        .on_change(move |v, window, _| {
                            flag.set(*v);
                            window.refresh();
                        }),
                );
            }
            if let Some(options) = &options {
                content = content.child(options.clone());
            }
            let accept_key = confirm.clone();
            let accept_click = confirm.clone();
            dialog
                .title(self.title.clone())
                .w(if self.preview.is_some() {
                    px(715.)
                } else {
                    px(448.)
                })
                .centered()
                .entrance(DialogEntrance::Fade)
                .overlay_closable(false)
                .child(
                    div()
                        .id("form-body")
                        .max_h((window.viewport_size().height - px(160.)).max(px(140.)))
                        .overflow_y_scroll()
                        .child(content),
                )
                .on_ok(move |_, window, cx| accept_key(window, cx))
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel")
                                .label(tr("Cancel", "取消"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("submit")
                                .label(self.submit.clone())
                                .when_else(self.danger, |b| b.danger(), |b| b.primary())
                                .on_click(move |_, window, cx| {
                                    let dialog = window.active_dialog(cx);
                                    if accept_click(window, cx)
                                        && let Some(id) = dialog
                                    {
                                        window.close_dialog_by_id(id, cx);
                                    }
                                }),
                        ),
                )
        });
    }
}
