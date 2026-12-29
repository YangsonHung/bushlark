use std::sync::Arc;

use bushlark_core::FileDiff;
use gpui_kit::component::{
    Disableable, Selectable, Sizable,
    button::{Button, ButtonVariants},
    diff::DiffFile,
    h_flex,
    input::{Editor, EditorState, InputEvent},
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::settings::{language, prefs};
use crate::shortcuts::SaveFile;
use crate::ui::{theme::palette, tool};

pub struct IndexEditor {
    pub file: Arc<FileDiff>,
    panes: [Entity<EditorState>; 3],
    initial: SharedString,
    synchronized: bool,
}

pub struct SaveIndex(pub String);
impl EventEmitter<SaveIndex> for IndexEditor {}

impl Focusable for IndexEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.panes[1].focus_handle(cx)
    }
}

impl IndexEditor {
    pub fn new(path: &str, file: Arc<FileDiff>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let language = DiffFile::unchanged(path.to_owned(), "").language();
        let panes = file
            .text_layers()
            .expect("editable text layers")
            .map(|text| {
                cx.new(|cx| {
                    EditorState::new(w, cx)
                        .language(language.clone())
                        .line_number(!prefs(cx).hide_numbers)
                        .soft_wrap(prefs(cx).wrap)
                        .smart_indent(false)
                        .auto_close(false)
                        .searchable(true)
                        .default_value(text.to_owned())
                })
            });
        cx.subscribe(&panes[1], |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let initial = panes[1].read(cx).value();
        Self {
            file,
            panes,
            initial,
            synchronized: true,
        }
    }

    pub fn dirty(&self, cx: &App) -> bool {
        self.panes[1].read(cx).value() != self.initial
    }

    fn replace(&self, side: usize, w: &mut Window, cx: &mut Context<Self>) {
        let value = if side == 1 {
            self.initial.clone()
        } else {
            self.panes[side].read(cx).value()
        };
        self.panes[1].update(cx, |editor, cx| {
            editor.set_value(value, w, cx);
            editor.focus(w, cx);
        });
        cx.notify();
    }

    fn save(&self, cx: &mut Context<Self>) {
        if !self.dirty(cx) {
            return;
        }
        let mut text = self.panes[1].read(cx).value().to_string();
        let original = self.file.text_layers().unwrap()[1];
        if original.contains("\r\n") && !original.replace("\r\n", "").contains('\n') {
            text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        }
        cx.emit(SaveIndex(text));
    }

    fn pane(&self, i: usize, name: &'static str, cx: &Context<Self>) -> AnyElement {
        let tr = language(cx);
        let p = palette(cx);
        let controls = h_flex()
            .px_2()
            .h(px(34.))
            .gap_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(p.line)
            .when(i == 2, |el| {
                el.child(
                    tool(
                        "use-working",
                        Glyph::ArrowLeft,
                        tr("Use working tree text", "使用工作区内容"),
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.replace(2, w, cx))),
                )
            })
            .child(div().flex_1().child(name))
            .when(i == 0, |el| {
                el.child(
                    tool(
                        "use-head",
                        Glyph::ArrowRight,
                        tr("Use HEAD text", "使用 HEAD 内容"),
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.replace(0, w, cx))),
                )
            })
            .when(i == 1, |el| {
                el.child(
                    tool(
                        "reset-index-draft",
                        Glyph::Undo2,
                        tr("Reset draft", "重置草稿"),
                    )
                    .disabled(!self.dirty(cx))
                    .on_click(cx.listener(|this, _, w, cx| this.replace(1, w, cx))),
                )
            });
        v_flex()
            .size_full()
            .border_r_1()
            .border_color(p.line)
            .child(controls)
            .child(
                div().flex_1().min_h_0().overflow_hidden().child(
                    Editor::new(&self.panes[i])
                        .aria_label(name)
                        .size_full()
                        .appearance(false)
                        .bordered(false)
                        .readonly(i != 1),
                ),
            )
            .on_scroll(cx.listener(move |this, _, w, cx| {
                if !this.synchronized {
                    return;
                }
                cx.on_next_frame(w, move |this, _, cx| {
                    let position = this.panes[i].read(cx).scroll_offset();
                    for (index, pane) in this.panes.iter().enumerate() {
                        if index != i {
                            pane.update(cx, |editor, cx| editor.set_scroll_offset(position, cx));
                        }
                    }
                });
            }))
            .into_any_element()
    }
}

impl Render for IndexEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = language(cx);
        let p = palette(cx);
        let mut panes = h_resizable("index-edit");
        for (index, title) in [
            "HEAD",
            tr("Staging Area", "暂存区"),
            tr("Working Tree", "工作区"),
        ]
        .into_iter()
        .enumerate()
        {
            panes = panes.child(
                resizable_panel()
                    .size_range(px(160.)..px(3000.))
                    .child(self.pane(index, title, cx)),
            );
        }
        v_flex()
            .size_full()
            .on_action(cx.listener(|this, _: &SaveFile, _, cx| this.save(cx)))
            .child(div().flex_1().min_h_0().child(panes))
            .child(
                h_flex()
                    .p_2()
                    .gap_2()
                    .border_t_1()
                    .border_color(p.line)
                    .child(
                        tool(
                            "linked-scroll",
                            Glyph::Link,
                            tr("Synchronize scrolling", "同步滚动"),
                        )
                        .selected(self.synchronized)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.synchronized = !this.synchronized;
                            cx.notify();
                        })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("save-index")
                            .primary()
                            .small()
                            .label(tr("Save to Index", "保存到暂存区"))
                            .disabled(!self.dirty(cx))
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    ),
            )
    }
}
