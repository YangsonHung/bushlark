use std::{ops::Range, rc::Rc};

use bushlark_core::{ConflictChoice, ConflictFile, ConflictKind};
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    diff::{DiffConflict, DiffConflictResolution, DiffFile},
    h_flex,
    input::{
        Editor, EditorState, Enter, GutterStyle, InputEvent, LineDecoration,
        LineDecorationCollection, LineDecorationProvider, RopeExt, Undo,
    },
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use crate::settings::{language, prefs};
use crate::shortcuts;
use crate::ui::{label, theme::palette, tool};

pub enum MergeEvent {
    Resolve(ConflictChoice),
    Cancel,
}

pub struct MergeEditor {
    kind: ConflictKind,
    path: SharedString,
    rebase: bool,
    ours: Document,
    theirs: Document,
    base: Document,
    result: Document,
    original: Option<SharedString>,
    show_base: bool,
    conflicts: Vec<DiffConflict>,
    active: usize,
    incomplete: bool,
    marks: Option<LineDecorationCollection>,
}

impl EventEmitter<MergeEvent> for MergeEditor {}

enum Document {
    Missing,
    Binary(usize),
    Text(Entity<EditorState>),
}

impl Document {
    fn new(
        bytes: Option<Vec<u8>>,
        language: &SharedString,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let Some(bytes) = bytes else {
            return Self::Missing;
        };
        let size = bytes.len();
        let Ok(text) = String::from_utf8(bytes) else {
            return Self::Binary(size);
        };
        if text.contains('\0') {
            return Self::Binary(size);
        }
        Self::Text(cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language.clone())
                .smart_indent(false)
                .auto_close(false)
                .line_number(!prefs(cx).hide_numbers)
                .soft_wrap(prefs(cx).wrap)
                .default_value(text)
        }))
    }

    fn view(&self, name: &'static str, readonly: bool, cx: &App) -> impl IntoElement {
        let tr = language(cx);
        let mut panel = v_flex()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(palette(cx).paper);
        let message = match self {
            Self::Text(editor) => {
                return panel.child(
                    Editor::new(editor)
                        .aria_label(name)
                        .appearance(false)
                        .bordered(false)
                        .readonly(readonly)
                        .gutter_style(
                            GutterStyle::default()
                                .with_gap(px(8.))
                                .with_line_number_font_size(px(11.)),
                        )
                        .size_full(),
                );
            }
            Self::Missing => tr("Not present", "无此文件").to_owned(),
            Self::Binary(bytes) => format!("{}\n{bytes} B", tr("Non-text file", "非文本文件")),
        };
        panel = panel
            .items_center()
            .justify_center()
            .text_center()
            .text_color(palette(cx).muted);
        panel.child(message)
    }

    fn ends_in(&self, last_line: &str, cx: &App) -> bool {
        let Self::Text(source) = self else {
            return false;
        };
        let source = source.read(cx).value();
        !source.ends_with('\n') && source.rsplit('\n').next() == Some(last_line)
    }

    fn reveal(&self, snippet: &str, cx: &mut App) {
        let Self::Text(editor) = self else { return };
        let needle = snippet.trim_end_matches(['\n', '\r']);
        if needle.is_empty() {
            return;
        }
        let text = editor.read(cx).value();
        let mut matches = text.match_indices(needle);
        let range = match (matches.next(), matches.next()) {
            (Some((offset, _)), None) => offset..offset + needle.len(),
            _ => 0..0,
        };
        editor.update(cx, |state, cx| state.set_selected_range(range, cx));
    }
}

struct Highlight(DiffConflict);

impl LineDecorationProvider for Highlight {
    fn line_decorations(&self, visible: Range<usize>, cx: &App) -> Vec<LineDecoration> {
        let colors = palette(cx);
        let block = &self.0;
        let start = visible.start.max(block.lines().start - 1);
        let end = visible.end.min(block.lines().end - 1);
        (start..end)
            .map(|row| {
                let color = if block.current_lines().contains(&(row + 1)) {
                    colors.lanes[3]
                } else if block.incoming_lines().contains(&(row + 1)) {
                    colors.lanes[2]
                } else {
                    colors.warn
                };
                LineDecoration::new(row).with_background(color.opacity(0.14))
            })
            .collect()
    }
}

fn bytes(editor: &EditorState, lines: Range<usize>) -> Range<usize> {
    let text = editor.text();
    text.line_start_offset(lines.start - 1)..text.line_start_offset(lines.end - 1)
}

impl MergeEditor {
    pub fn new(
        file: ConflictFile,
        rebase: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let path: SharedString = file.path.into();
        let syntax = DiffFile::unchanged(path.clone(), "").language();
        let result = if file.kind == ConflictKind::File {
            Document::new(file.working, &syntax, window, cx)
        } else {
            Document::Missing
        };
        let original = if let Document::Text(editor) = &result {
            cx.subscribe(editor, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.scan(cx);
                    cx.notify();
                }
            })
            .detach();
            Some(editor.read(cx).value())
        } else {
            None
        };
        let mut this = Self {
            kind: file.kind,
            path,
            rebase,
            ours: Document::new(file.ours, &syntax, window, cx),
            theirs: Document::new(file.theirs, &syntax, window, cx),
            base: Document::new(file.base, &syntax, window, cx),
            result,
            original,
            show_base: file.kind != ConflictKind::File,
            conflicts: vec![],
            active: 0,
            incomplete: false,
            marks: None,
        };
        this.scan(cx);
        this.reveal(cx);
        this
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        let Document::Text(editor) = &self.result else {
            return;
        };
        let text = editor.read(cx).value();
        self.conflicts = DiffFile::parse_conflicts(self.path.clone(), &text)
            .map(|file| file.conflicts().to_vec())
            .unwrap_or_default();
        let parsed: usize = self
            .conflicts
            .iter()
            .map(|block| 3 + usize::from(block.base_lines().is_some()))
            .sum();
        let markers = text
            .lines()
            .filter(|line| {
                *line == "======="
                    || ["<<<<<<<", ">>>>>>>", "|||||||"].iter().any(|marker| {
                        line.strip_prefix(marker).is_some_and(|rest| {
                            rest.is_empty()
                                || rest.starts_with(' ')
                                || rest.starts_with(&marker[..1])
                        })
                    })
            })
            .count();
        self.incomplete = text.contains('\0') || markers != parsed;
        self.active = self.active.min(self.conflicts.len().saturating_sub(1));
        self.highlight(cx);
    }

    fn highlight(&mut self, cx: &mut Context<Self>) {
        let Document::Text(editor) = &self.result else {
            return;
        };
        let Some(block) = self.conflicts.get(self.active) else {
            if let Some(marks) = &self.marks {
                marks.clear(cx);
            }
            return;
        };
        let highlight = Rc::new(Highlight(block.clone()));
        if let Some(marks) = &self.marks {
            marks.set_provider(highlight, cx);
        } else {
            self.marks = Some(editor.update(cx, |state, cx| {
                state.create_line_decorations_collection(highlight, cx)
            }));
        }
    }

    fn reveal(&self, cx: &mut Context<Self>) {
        let Document::Text(editor) = &self.result else {
            return;
        };
        let Some(block) = self.conflicts.get(self.active) else {
            return;
        };
        let state = editor.read(cx);
        let value = state.value();
        let start = bytes(state, block.lines()).start;
        let left = bytes(state, block.current_lines());
        let right = bytes(state, block.incoming_lines());
        let base = block.base_lines().map(|range| bytes(state, range));
        self.ours.reveal(&value[left], cx);
        self.theirs.reveal(&value[right], cx);
        if let Some(range) = base {
            self.base.reveal(&value[range], cx);
        }
        editor.update(cx, |state, cx| state.set_selected_range(start..start, cx));
    }

    fn navigate(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.conflicts.len();
        if count == 0 {
            return;
        }
        self.active = (self.active + if forward { 1 } else { count - 1 }) % count;
        self.highlight(cx);
        self.reveal(cx);
        cx.notify();
    }

    fn accept(
        &mut self,
        choice: DiffConflictResolution,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Document::Text(editor) = &self.result else {
            return;
        };
        let Some(block) = self.conflicts.get(self.active) else {
            return;
        };
        let state = editor.read(cx);
        let value = state.value();
        let left = &value[bytes(state, block.current_lines())];
        let right = &value[bytes(state, block.incoming_lines())];
        let (mut replacement, source) = match choice {
            DiffConflictResolution::Current => (left.to_owned(), &self.ours),
            DiffConflictResolution::Incoming => (right.to_owned(), &self.theirs),
            DiffConflictResolution::Both => (
                format!("{left}{right}"),
                if right.is_empty() {
                    &self.ours
                } else {
                    &self.theirs
                },
            ),
            _ => return,
        };
        let span = bytes(state, block.lines());
        if span.end == value.len()
            && let Some(content) = replacement.strip_suffix('\n')
        {
            let content = content.strip_suffix('\r').unwrap_or(content);
            if source.ends_in(content.rsplit('\n').next().unwrap_or_default(), cx) {
                replacement.truncate(content.len());
            }
        }
        editor.update(cx, |state, cx| {
            state.replace_ranges([(span, replacement)], window, cx);
            state.focus(window, cx);
        });
        self.show_base = false;
        self.scan(cx);
        self.reveal(cx);
        cx.notify();
    }

    fn submit(&self, cx: &mut Context<Self>) {
        if self.incomplete || !self.conflicts.is_empty() {
            return;
        }
        let choice = match &self.result {
            Document::Missing => return,
            Document::Binary(_) => ConflictChoice::Working,
            Document::Text(editor) => {
                let value = editor.read(cx).value();
                if self.original.as_ref() == Some(&value) {
                    ConflictChoice::Working
                } else {
                    let crlf = self.original.as_ref().is_some_and(|text| {
                        text.contains("\r\n")
                            && text
                                .split_inclusive('\n')
                                .all(|line| !line.ends_with('\n') || line.ends_with("\r\n"))
                    });
                    let text = if crlf {
                        value.replace("\r\n", "\n").replace('\n', "\r\n")
                    } else {
                        value.to_string()
                    };
                    ConflictChoice::Edited(text)
                }
            }
        };
        cx.emit(MergeEvent::Resolve(choice));
    }
}

impl Render for MergeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = language(cx);
        let p = palette(cx);
        let left = if self.rebase {
            tr("Upstream", "上游")
        } else {
            tr("Ours", "当前版本")
        };
        let right = if self.rebase {
            tr("Replayed", "重放提交")
        } else {
            tr("Theirs", "传入版本")
        };
        let center = if self.show_base {
            tr("Base", "共同祖先")
        } else {
            tr("Result", "合并结果")
        };
        let count = self.conflicts.len();
        let unresolved = count > 0 || self.incomplete;
        let status = if self.incomplete {
            tr("Check markers", "检查冲突标记").to_owned()
        } else if count > 0 {
            format!("{} {} / {}", tr("Conflict", "冲突"), self.active + 1, count)
        } else if matches!(self.result, Document::Text(_)) {
            tr("No markers", "无冲突标记").to_owned()
        } else {
            String::new()
        };
        let editable = self.kind == ConflictKind::File;
        let toolbar = h_flex()
            .h(px(36.))
            .flex_shrink_0()
            .px_2()
            .gap_1()
            .bg(p.chrome)
            .border_b_1()
            .border_color(p.line)
            .child(label(self.path.clone()).flex_1().pl_1())
            .child(label(status).text_color(if unresolved { p.warn } else { p.muted }))
            .when(!editable, |bar| {
                bar.child(
                    label(if self.kind == ConflictKind::Submodule {
                        tr("Submodule commit", "子模块提交")
                    } else {
                        tr("Symbolic link", "符号链接")
                    })
                    .text_color(p.muted),
                )
            })
            .when(editable, |bar| {
                bar.child(
                    tool(
                        "merge-prev",
                        Glyph::ChevronUp,
                        tr("Previous conflict (⇧F7)", "上一处冲突 (⇧F7)"),
                    )
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.navigate(false, cx))),
                )
                .child(
                    tool(
                        "merge-next",
                        Glyph::ChevronDown,
                        tr("Next conflict (F7)", "下一处冲突 (F7)"),
                    )
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.navigate(true, cx))),
                )
                .child(
                    Button::new("merge-base")
                        .small()
                        .ghost()
                        .label(if self.show_base {
                            tr("Show result", "查看结果")
                        } else {
                            tr("Show base", "查看祖先")
                        })
                        .disabled(matches!(self.base, Document::Missing))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_base = !this.show_base;
                            cx.notify();
                        })),
                )
                .child(
                    tool(
                        "merge-undo",
                        Glyph::Undo2,
                        tr("Undo last change", "撤销上一步"),
                    )
                    .disabled(!matches!(self.result, Document::Text(_)) || self.show_base)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Document::Text(editor) = &this.result {
                            editor.read(cx).focus_handle(cx).focus(window, cx);
                            window.dispatch_action(Box::new(Undo), cx);
                        }
                    })),
                )
            });
        let column = |title, color, button: Button, panel: &Document, readonly, right_side| {
            let button = button.disabled(count == 0 || self.show_base || self.incomplete);
            let header = h_flex()
                .flex_shrink_0()
                .h(px(34.))
                .px_2()
                .gap_1()
                .bg(p.surface)
                .border_b_1()
                .border_color(p.line)
                .when(right_side, |row| row.flex_row_reverse())
                .child(
                    h_flex()
                        .min_w_0()
                        .flex_1()
                        .gap_1()
                        .child(div().size(px(7.)).flex_shrink_0().rounded_full().bg(color))
                        .child(label(title).font_weight(FontWeight::MEDIUM)),
                );
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .child(header.when(editable, |header| header.child(button)))
                .child(panel.view(title, readonly, cx))
        };
        let panels = h_flex()
            .min_h_0()
            .flex_1()
            .w_full()
            .gap(px(1.))
            .bg(p.line)
            .child(column(
                left,
                p.lanes[3],
                tool(
                    "merge-left",
                    Glyph::ArrowRight,
                    tr("Accept left change", "接受左侧更改"),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.accept(DiffConflictResolution::Current, window, cx)
                })),
                &self.ours,
                true,
                false,
            ))
            .child(column(
                center,
                p.warn,
                Button::new("merge-both")
                    .small()
                    .ghost()
                    .label(tr("Both", "双方"))
                    .tooltip(tr("Accept left, then right", "先接受左侧，再接受右侧"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.accept(DiffConflictResolution::Both, window, cx)
                    })),
                if self.show_base {
                    &self.base
                } else {
                    &self.result
                },
                self.show_base,
                false,
            ))
            .child(column(
                right,
                p.lanes[2],
                tool(
                    "merge-right",
                    Glyph::ArrowLeft,
                    tr("Accept right change", "接受右侧更改"),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.accept(DiffConflictResolution::Incoming, window, cx)
                })),
                &self.theirs,
                true,
                true,
            ));
        let footer = h_flex()
            .flex_shrink_0()
            .h(px(40.))
            .px_2()
            .gap_1()
            .bg(p.chrome)
            .border_t_1()
            .border_color(p.line)
            .when(!matches!(self.ours, Document::Missing), |row| {
                row.child(
                    Button::new("merge-use-left")
                        .small()
                        .label(if editable {
                            tr("Use left file", "使用左侧文件")
                        } else {
                            tr("Use left", "采用左侧")
                        })
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(MergeEvent::Resolve(ConflictChoice::Ours))
                        })),
                )
            })
            .when(!matches!(self.theirs, Document::Missing), |row| {
                row.child(
                    Button::new("merge-use-right")
                        .small()
                        .label(if editable {
                            tr("Use right file", "使用右侧文件")
                        } else {
                            tr("Use right", "采用右侧")
                        })
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(MergeEvent::Resolve(ConflictChoice::Theirs))
                        })),
                )
            })
            .child(
                Button::new("merge-delete")
                    .small()
                    .ghost()
                    .text_color(p.danger)
                    .label(match self.kind {
                        ConflictKind::File => tr("Delete file", "删除文件"),
                        ConflictKind::SymbolicLink => tr("Remove link", "删除链接"),
                        ConflictKind::Submodule => tr("Remove from index", "从索引移除"),
                    })
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(MergeEvent::Resolve(ConflictChoice::Delete))
                    })),
            )
            .child(div().flex_1())
            .child(
                Button::new("merge-cancel")
                    .small()
                    .ghost()
                    .label(tr("Cancel", "取消"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(MergeEvent::Cancel))),
            )
            .when(editable, |row| {
                row.child(
                    Button::new("merge-resolve")
                        .small()
                        .primary()
                        .label(if matches!(self.result, Document::Text(_)) {
                            tr("Apply result", "应用结果")
                        } else {
                            tr("Use working file", "使用工作区文件")
                        })
                        .disabled(
                            unresolved
                                || self.show_base
                                || matches!(self.result, Document::Missing),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                )
            });
        v_flex()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .text_size(px(12.))
            .text_color(p.ink)
            .key_context("Comparison")
            .capture_action(cx.listener(|this, action: &Enter, window, cx| {
                let Document::Text(result) = &this.result else {
                    return;
                };
                let editor = result.read(cx);
                if this.show_base
                    || action.secondary
                    || editor.is_composing()
                    || !editor.focus_handle(cx).is_focused(window)
                {
                    return;
                }
                let lines = editor
                    .selections()
                    .into_iter()
                    .map(|(range, _)| (range, "\n"));
                result.update(cx, |state, cx| state.replace_ranges(lines, window, cx));
                cx.stop_propagation();
            }))
            .on_action(
                cx.listener(|this, _: &shortcuts::NextChange, _, cx| this.navigate(true, cx)),
            )
            .on_action(
                cx.listener(|this, _: &shortcuts::PreviousChange, _, cx| this.navigate(false, cx)),
            )
            .child(toolbar)
            .child(panels)
            .child(footer)
    }
}
