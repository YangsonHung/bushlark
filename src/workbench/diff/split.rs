use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use gpui_kit::{
    base::{
        ScrollableMask, Scrollbar, SelectableText, TextSelectionContentKey, TextSelectionHandle,
    },
    component::{
        ActiveTheme,
        diff::{DiffLinePosition, DiffLineRange},
    },
    *,
};

use super::{
    document::{self, Document, Edit, Line},
    *,
};

const HEIGHT: Pixels = px(22.);
const FONT: Pixels = px(13.);
const PADDING: Pixels = px(10.);
const SIDES: [DiffSide; 2] = [DiffSide::Original, DiffSide::Modified];

#[derive(Default)]
pub(super) struct Split {
    rows: [Vec<Row>; 2],
    bands: Vec<Band>,
    expanded: HashSet<usize>,
    layout: Option<Layout>,
    widest: Pixels,
    scroll: UniformListScrollHandle,
    horizontal: ScrollHandle,
    dragging: Option<usize>,
    anchor: Option<(usize, usize)>,
}

#[derive(PartialEq)]
struct Layout {
    wrap: Option<Pixels>,
    font: SharedString,
    context: Option<usize>,
}

enum Row {
    Code {
        line: usize,
        bytes: Range<usize>,
        edit: Option<usize>,
    },
    Fold {
        gap: usize,
        lines: Range<usize>,
    },
}

struct Band {
    rows: [Range<usize>; 2],
    edit: Option<usize>,
}

impl Edit {
    fn color(&self, p: crate::ui::theme::Palette) -> Hsla {
        if self.lines[0].is_empty() {
            p.editor.added
        } else if self.lines[1].is_empty() {
            p.editor.removed
        } else {
            p.editor.modified
        }
    }

    fn selection(&self) -> Vec<ChangeSelection> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(_, lines)| !lines.is_empty())
            .map(|(side, lines)| ChangeSelection::Lines {
                old: side == 0,
                start: lines.start + 1,
                end: lines.end,
            })
            .collect()
    }
}

impl Split {
    fn layout(&mut self, doc: &Document, layout: Layout, cx: &App) {
        if self.layout.as_ref() == Some(&layout) {
            return;
        }
        if self
            .layout
            .as_ref()
            .is_some_and(|old| old.context != layout.context)
        {
            self.expanded.clear();
        }
        self.rows.iter_mut().for_each(Vec::clear);
        self.bands.clear();
        self.widest = px(0.);
        let system = cx.text_system();
        let face = font(layout.font.clone());
        let font_id = system.resolve_font(&face);
        let mut wrapper = system.line_wrapper(face, FONT);
        let mut advances = HashMap::new();
        let mut append = |rows: &mut Vec<Row>, side: usize, lines: Range<usize>, edit| {
            for line in lines {
                let text = &doc.lines[side][line].text;
                let mut start = 0;
                if let Some(width) = layout.wrap {
                    for boundary in wrapper.wrap_line(
                        &[LineFragment::text(text)],
                        width,
                        IndentAdjustment::NoIndent,
                    ) {
                        rows.push(Row::Code {
                            line,
                            bytes: start..boundary.ix,
                            edit,
                        });
                        start = boundary.ix;
                    }
                } else {
                    let width = text
                        .chars()
                        .map(|ch| {
                            *advances
                                .entry(ch)
                                .or_insert_with(|| system.layout_width(font_id, FONT, ch))
                        })
                        .sum::<Pixels>();
                    self.widest = self.widest.max(width);
                }
                rows.push(Row::Code {
                    line,
                    bytes: start..text.len(),
                    edit,
                });
            }
        };

        let mut cursor = [0, 0];
        for gap in 0..=doc.edits.len() {
            let next = doc.edits.get(gap);
            let ends = [0, 1].map(|s| next.map_or(doc.lines[s].len(), |edit| edit.lines[s].start));
            let length = ends[0] - cursor[0];
            let keep = layout.context.unwrap_or(length);
            let head = if gap == 0 { 0 } else { keep };
            let tail = if next.is_none() { 0 } else { keep };
            if length > head + tail + 1 && !self.expanded.contains(&gap) {
                let folded = [0, 1].map(|s| {
                    let rows = &mut self.rows[s];
                    let lines = cursor[s] + head..ends[s] - tail;
                    append(rows, s, cursor[s]..lines.start, None);
                    let start = rows.len();
                    rows.push(Row::Fold {
                        gap,
                        lines: lines.clone(),
                    });
                    append(rows, s, lines.end..ends[s], None);
                    start..start + 1
                });
                self.bands.push(Band {
                    rows: folded,
                    edit: None,
                });
            } else {
                for s in 0..2 {
                    append(&mut self.rows[s], s, cursor[s]..ends[s], None);
                }
            }
            if let Some(edit) = next {
                let rows = [0, 1].map(|s| {
                    let rows = &mut self.rows[s];
                    let start = rows.len();
                    append(rows, s, edit.lines[s].clone(), Some(gap));
                    cursor[s] = edit.lines[s].end;
                    start..rows.len()
                });
                self.bands.push(Band {
                    rows,
                    edit: Some(gap),
                });
            }
        }
        self.layout = Some(layout);
    }

    pub(super) fn reveal(&mut self, position: &DiffLinePosition, doc: &Document, cx: &App) {
        let Some(layout) = self.layout.take() else {
            return;
        };
        let side = usize::from(position.side() == DiffSide::Modified);
        let line = position.line() - 1;
        let index = |rows: &[Row]| {
            rows.partition_point(|row| match row {
                Row::Code { line: number, .. } => *number < line,
                Row::Fold { lines, .. } => lines.end <= line,
            })
        };
        let mut row = index(&self.rows[side]);
        if let Some(Row::Fold { gap, .. }) = self.rows[side].get(row) {
            self.expanded.insert(*gap);
            self.layout(doc, layout, cx);
            row = index(&self.rows[side]);
        } else {
            self.layout = Some(layout);
        }
        self.scroll
            .scroll_to_item_strict(row, ScrollStrategy::Center);
    }

    fn paint(
        &self,
        doc: &Document,
        current: usize,
        bounds: Bounds<Pixels>,
        gutter: Pixels,
        window: &mut Window,
        cx: &App,
    ) {
        let p = palette(cx);
        let x = bounds.center().x;
        let left = x - gutter;
        let right = x + gutter;
        for edge in [left, right] {
            window.paint_quad(fill(
                Bounds::new(point(edge, bounds.top()), size(px(1.), bounds.size.height)),
                p.line,
            ));
        }
        let origin = bounds.top() + self.scroll.0.borrow().base_handle.offset().y;
        let y = |row| origin + HEIGHT * row as f32;
        let bend = gutter.min(px(17.));
        let curve = |path: &mut PathBuilder, ya, yb, dir: f32| {
            path.line_to(point(x - bend * dir, ya));
            path.cubic_bezier_to(point(x + bend * dir, yb), point(x, ya), point(x, yb));
            path.line_to(point(x + gutter * dir, yb));
        };
        let first = self
            .bands
            .partition_point(|b| y(b.rows[0].end.max(b.rows[1].end)) < bounds.top());
        for band in &self.bands[first..] {
            let [a, b] = &band.rows;
            if y(a.start.min(b.start)) > bounds.bottom() {
                break;
            }
            let Some(edit) = band.edit else {
                let mut line = PathBuilder::stroke(px(1.));
                let mid = |row| y(row) + HEIGHT / 2.;
                line.move_to(point(left, mid(a.start)));
                curve(&mut line, mid(a.start), mid(b.start), 1.);
                if let Ok(line) = line.build() {
                    window.paint_path(line, p.muted.opacity(0.45));
                }
                continue;
            };
            let color = doc.edits[edit].color(p);
            if a.is_empty() {
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(bounds.left(), y(a.start)),
                        point(left, y(a.start) + px(1.)),
                    ),
                    color.opacity(0.45),
                ));
            }
            if b.is_empty() {
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(right, y(b.start)),
                        point(bounds.right(), y(b.start) + px(1.)),
                    ),
                    color.opacity(0.45),
                ));
            }
            let mut band = PathBuilder::fill();
            band.move_to(point(left, y(a.start)));
            curve(&mut band, y(a.start), y(b.start), 1.);
            band.line_to(point(right, y(b.end)));
            curve(&mut band, y(b.end), y(a.end), -1.);
            band.close();
            if let Ok(path) = band.build() {
                window.paint_path(path, color.opacity(0.13));
            }
            for (old, new) in [(a.start, b.start), (a.end, b.end)] {
                let mut edge = PathBuilder::stroke(px(1.));
                edge.move_to(point(left, y(old)));
                curve(&mut edge, y(old), y(new), 1.);
                if let Ok(path) = edge.build() {
                    window.paint_path(
                        path,
                        color.opacity(if edit == current { 0.8 } else { 0.45 }),
                    );
                }
            }
        }
    }
}

fn wave(bounds: Bounds<Pixels>, _: (), window: &mut Window, cx: &mut App) {
    let mut path = PathBuilder::stroke(px(1.));
    let mut x = bounds.left();
    let y = bounds.center().y;
    let mut height = px(5.);
    path.move_to(point(x, y));
    while x < bounds.right() {
        path.curve_to(point(x + px(8.), y), point(x + px(4.), y + height));
        height = -height;
        x += px(8.);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, palette(cx).muted.opacity(0.45));
    }
}

impl Comparison {
    pub(super) fn split_view(&mut self, cx: &Context<Self>) -> AnyElement {
        let doc = self.content.prepared.document.as_ref().unwrap();
        let p = palette(cx);
        let digits = doc
            .lines
            .iter()
            .map(|lines| lines.len())
            .max()
            .unwrap()
            .to_string()
            .len();
        let gutter = if prefs(cx).hide_numbers {
            px(36.)
        } else {
            px(52. + digits as f32 * 8.)
        };
        let width = self.width;
        let available = (width / 2. - gutter - PADDING * 2.).max(px(40.));
        let font = Region::Diff.font(cx);
        self.split.layout(
            doc,
            Layout {
                wrap: prefs(cx).wrap.then_some(available),
                context: self.state.read(cx).context_lines(),
                font: font.clone(),
            },
            cx,
        );
        let overflow = (self.split.widest - available).max(px(0.));
        let owner = cx.entity();
        let drawing = owner.clone();
        let horizontal = self.split.horizontal.clone();
        let scroll = &self.split.scroll;
        let rows = self.split.rows[0].len().max(self.split.rows[1].len());
        let needs_trailing_control = self.split.bands.last().is_some_and(|last| {
            last.edit.is_some() && last.rows.iter().any(|range| range.start == rows)
        });
        let count = rows + usize::from(needs_trailing_control);
        let list = uniform_list("split-lines", count, move |range, _, cx| {
            owner.update(cx, |this, cx| {
                let Some(doc) = &this.content.prepared.document else {
                    return vec![];
                };
                let offset = (-this.split.horizontal.offset().x).min(overflow);
                range
                    .map(|row| {
                        let cells = [0, 1].map(|side| this.split_cell(doc, side, row, cx));
                        let [left, right] = cells;
                        h_flex()
                            .id(("split-row", row))
                            .relative()
                            .left(offset)
                            .w(width)
                            .h(HEIGHT)
                            .child(left)
                            .child(this.gutter(doc, 0, row, gutter, cx))
                            .child(this.gutter(doc, 1, row, gutter, cx))
                            .child(right)
                    })
                    .collect()
            })
        })
        .track_scroll(scroll)
        .w(width + overflow)
        .h_full();
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(p.editor.background)
            .text_color(p.editor.ink)
            .font_family(font)
            .font_weight(FontWeight::NORMAL)
            .text_size(FONT)
            .line_height(HEIGHT)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let this = drawing.read(cx);
                        if let Some(doc) = &this.content.prepared.document {
                            this.split
                                .paint(doc, this.change, bounds, gutter, window, cx);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .id("split-horizontal")
                    .size_full()
                    .overflow_x_hidden()
                    .track_scroll(&horizontal)
                    .child(list),
            )
            .when(overflow > px(0.), |el| {
                el.child(ScrollableMask::new(Axis::Horizontal, &horizontal))
                    .child(Scrollbar::horizontal(&horizontal))
            })
            .child(Scrollbar::vertical(scroll))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.split.dragging = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.split.dragging = None),
            )
            .into_any_element()
    }

    fn gutter(
        &self,
        doc: &Document,
        side: usize,
        row: usize,
        width: Pixels,
        cx: &Context<Self>,
    ) -> AnyElement {
        let p = palette(cx);
        let rows = &self.split.rows[side];
        let band = self
            .split
            .bands
            .partition_point(|b| b.rows[side].start < row);
        let edit = self
            .split
            .bands
            .get(band)
            .filter(|b| b.rows[side].start == row)
            .and_then(|b| b.edit);
        let mut lane = h_flex()
            .id(if side == 0 {
                "old-gutter"
            } else {
                "new-gutter"
            })
            .w(width)
            .h(HEIGHT)
            .flex_shrink_0()
            .when(side == 0, |el| el.flex_row_reverse())
            .gap(px(4.))
            .px(px(3.));
        if !prefs(cx).hide_numbers {
            lane = lane.child(div().w(px(12.)).flex_shrink_0());
            let mut number = div().w(width - px(46.)).flex_shrink_0().into_any_element();
            if let Some(Row::Code { line, bytes, edit }) = rows.get(row)
                && bytes.start == 0
            {
                let n = *line + 1;
                let tr = language(cx);
                let title = if side == 0 {
                    tr("Original line", "原始行")
                } else {
                    tr("Modified line", "修改后行")
                };
                number = div()
                    .id(("line", *line))
                    .test_support()
                    .role(accesskit::Role::Button)
                    .aria_label(format!("{title} {n}"))
                    .w(width - px(46.))
                    .flex_shrink_0()
                    .h_full()
                    .text_right()
                    .text_size(px(12.))
                    .cursor_pointer()
                    .text_color(if edit.is_some() { p.ink } else { p.muted })
                    .hover(|el| el.text_color(p.accent).bg(p.hover))
                    .child(n.to_string())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                            this.focus(w, cx);
                            this.split.dragging = Some(side);
                            this.select_line(side, n, e.modifiers.shift, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                        if this.split.dragging == Some(side)
                            && e.pressed_button == Some(MouseButton::Left)
                        {
                            this.select_line(side, n, true, cx);
                        }
                    }))
                    .into_any_element();
            }
            lane = lane.child(number);
        }
        if let Some(index) = edit
            && doc.edits[index].hunk < self.content.prepared.anchors.len()
        {
            lane = lane.child(self.edit_control(&doc.edits[index], side, index, cx));
        }
        lane.into_any_element()
    }

    fn select_line(&mut self, side: usize, line: usize, extend: bool, cx: &mut Context<Self>) {
        let current = self.state.read(cx).selected_lines();
        let anchor = match self.split.anchor {
            Some((s, n)) if extend && current.is_some() && s == side => n,
            _ => {
                self.split.anchor = Some((side, line));
                line
            }
        };
        let range = DiffLineRange::new(
            self.content.prepared.files[0].path().clone(),
            SIDES[side],
            anchor,
            line,
        );
        if current.as_ref() != Some(&range) {
            self.state
                .update(cx, |state, cx| state.set_selected_lines(Some(range), cx));
            cx.notify();
        }
    }

    pub(super) fn split_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt {
            return;
        }
        let scroll = self.split.scroll.0.borrow().base_handle.clone();
        let height = scroll.bounds().size.height;
        let offset = scroll.offset().y;
        let max = scroll.max_offset().y;
        if key.modifiers.platform {
            if key.key == "c" && self.state.read(cx).selected_lines().is_some() {
                copy_text(self.state.read(cx).selected_text(cx), cx);
                cx.stop_propagation();
            }
            return;
        }
        let y = match key.key.as_str() {
            "up" | "down" if key.modifiers.shift => {
                if let Some(range) = self.state.read(cx).selected_lines() {
                    let side = usize::from(range.side() == DiffSide::Modified);
                    let anchor = self.split.anchor.map_or(range.start(), |(_, n)| n);
                    let end = if anchor == range.start() {
                        range.end()
                    } else {
                        range.start()
                    };
                    let line = if key.key == "up" {
                        end.saturating_sub(1).max(1)
                    } else {
                        end + 1
                    };
                    self.select_line(side, line, true, cx);
                }
                return;
            }
            "up" => offset + HEIGHT,
            "down" => offset - HEIGHT,
            "pageup" => offset + height,
            "pagedown" => offset - height,
            "home" => px(0.),
            "end" => -max,
            "left" | "right" => {
                let horizontal = &self.split.horizontal;
                let delta = if key.key == "left" { px(40.) } else { px(-40.) };
                let x = (horizontal.offset().x + delta).clamp(-horizontal.max_offset().x, px(0.));
                horizontal.set_offset(point(x, px(0.)));
                offset
            }
            _ => return,
        };
        scroll.set_offset(point(px(0.), y.clamp(-max, px(0.))));
        cx.notify();
        cx.stop_propagation();
    }

    fn edit_control(
        &self,
        edit: &Edit,
        side: usize,
        index: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Origin::Change { diff, staged } = &self.content.source else {
            return div().into_any_element();
        };
        let tr = language(cx);
        if side == 0 {
            let lines = edit.selection();
            let (icon, action, tip) = if *staged {
                (
                    Glyph::ChevronsRight,
                    ChangeAction::Unstage,
                    tr("Unstage change", "取消暂存此处更改"),
                )
            } else {
                (
                    Glyph::ChevronsLeft,
                    ChangeAction::Stage,
                    tr("Stage change", "暂存此处更改"),
                )
            };
            return tool(("stage-marker", index), icon, tip)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change = index;
                    cx.emit(CompareEvent::Apply(action, lines.clone()));
                }))
                .into_any_element();
        }
        let checked = self.checked.read(cx);
        if checked.uses_index(cx) {
            return div().into_any_element();
        }
        let chosen = checked.part(&diff.file_id);
        let opposite = checked
            .selected_staged(diff)
            .is_some_and(|side| side != *staged);
        let included = self.included(edit, cx);
        let tip = if opposite {
            tr(
                "Clear the other side's selection first",
                "请先取消另一侧的选择",
            )
        } else if included {
            tr("Exclude from commit", "从提交中排除")
        } else {
            tr("Include in commit", "包含在提交中")
        };
        let partial = chosen.is_some_and(|part| {
            part.staged == *staged
                && !included
                && edit.changed_lines().any(|line| part.lines.contains(&line))
        });
        commit_checkbox(
            ("include-edit", index),
            tip,
            included,
            partial,
            cx,
            cx.listener(move |this, _, _, cx| {
                let Origin::Change { diff, staged } = &this.content.source else {
                    return;
                };
                let doc = this.content.prepared.document.as_ref().unwrap();
                let picks = doc.edits[index].changed_lines().collect::<Vec<_>>();
                this.checked.update(cx, |checked, cx| {
                    if checked.part(&diff.file_id).is_none() && included {
                        let all = doc
                            .edits
                            .iter()
                            .flat_map(Edit::changed_lines)
                            .collect::<Vec<_>>();
                        checked.toggle_part(diff.clone(), *staged, &all);
                    }
                    checked.toggle_part(diff.clone(), *staged, &picks);
                    cx.notify();
                });
                this.change = index;
                cx.notify();
            }),
        )
        .disabled(opposite)
        .when(opposite, |el| el.opacity(0.5))
        .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
        .into_any_element()
    }

    pub(super) fn included(&self, edit: &Edit, cx: &App) -> bool {
        let Origin::Change { diff, staged } = &self.content.source else {
            return false;
        };
        let checked = self.checked.read(cx);
        checked.selected_staged(diff) == Some(*staged)
            && checked
                .part(&diff.file_id)
                .is_none_or(|part| edit.changed_lines().all(|line| part.lines.contains(&line)))
    }

    fn split_cell(
        &self,
        doc: &Document,
        side: usize,
        row: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let cell = div().flex_1().min_w_0().h(HEIGHT).overflow_hidden();
        let Some(item) = self.split.rows[side].get(row) else {
            return cell.into_any_element();
        };
        let (line, bytes, edit) = match item {
            Row::Fold { gap, lines } => {
                let gap = *gap;
                let tr = language(cx);
                let tip = format!(
                    "{} {}",
                    tr("Expand unchanged lines", "展开未更改行"),
                    lines.len()
                );
                return cell
                    .id(if side == 0 { "fold-left" } else { "fold-right" })
                    .test_support()
                    .cursor_pointer()
                    .role(accesskit::Role::Button)
                    .aria_label(tip)
                    .hover(|el| el.bg(palette(cx).hover))
                    .child(canvas(|_, _, _| (), wave).size_full())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.split.expanded.insert(gap);
                        this.split.layout = None;
                        cx.notify();
                    }))
                    .into_any_element();
            }
            Row::Code { line, bytes, edit } => (*line, bytes, edit.map(|i| &doc.edits[i])),
        };
        let p = palette(cx);
        let number = line + 1;
        let selected = self.state.read(cx).selected_lines().is_some_and(|range| {
            range.side() == SIDES[side]
                && (range.start().min(range.end())..=range.start().max(range.end()))
                    .contains(&number)
        });
        let Line {
            start,
            text,
            syntax,
        } = &doc.lines[side][line];
        let mut marks = Vec::new();
        let mut cell = cell;
        if let Some(edit) = edit {
            let color = edit.color(p);
            cell = cell.bg(p.editor.line_background(color));
            let offset = line - edit.lines[side].start;
            if let Some(unit) = self.state.read(cx).inline_unit()
                && offset < edit.lines[1 - side].len()
            {
                let [before, after] =
                    [0, 1].map(|s| doc.lines[s][edit.lines[s].start + offset].text.as_str());
                let mut spans = document::inline(before, after, unit);
                marks.extend(spans[side].drain(..).map(|span| {
                    (
                        span,
                        HighlightStyle {
                            background_color: Some(p.editor.word_background(color)),
                            ..Default::default()
                        },
                    )
                }));
            }
        }
        if let Some(input) = &self.find {
            let query = input.read(cx).value().replace('\t', "    ");
            if !query.is_empty() {
                marks.extend(text.match_indices(&query).map(|(start, matched)| {
                    (
                        start..start + matched.len(),
                        HighlightStyle {
                            background_color: Some(p.search_background()),
                            color: Some(p.editor.ink),
                            ..Default::default()
                        },
                    )
                }));
            }
        }
        let theme = &cx.theme().highlight_theme;
        let syntax = syntax
            .iter()
            .filter_map(|(range, name)| Some((range.clone(), theme.style(name)?)));
        let styles = combine_highlights(syntax, marks).filter_map(|(range, style)| {
            let start = range.start.max(bytes.start);
            let end = range.end.min(bytes.end);
            (start < end).then(|| (start - bytes.start..end - bytes.start, style))
        });
        let visible = if bytes.len() == text.len() {
            text.clone()
        } else {
            SharedString::from(text[bytes.clone()].to_owned())
        };
        let offset = if prefs(cx).wrap {
            px(0.)
        } else {
            self.split.horizontal.offset().x
        };
        cell.when(selected, |el| el.bg(p.accent_light))
            .px(PADDING)
            .whitespace_nowrap()
            .child(
                div()
                    .id(if side == 0 {
                        "old-source"
                    } else {
                        "new-source"
                    })
                    .test_support()
                    .role(accesskit::Role::Label)
                    .aria_value(visible.clone())
                    .relative()
                    .left(offset)
                    .child(SourceText {
                        side,
                        row,
                        source: doc.source[side].clone(),
                        line_start: *start,
                        fragment_start: bytes.start,
                        visible,
                        styles: styles.collect(),
                    }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.focus(w, cx);
                    if this.state.read(cx).selected_lines().is_some() {
                        this.state
                            .update(cx, |state, cx| state.set_selected_lines(None, cx));
                        cx.notify();
                    }
                }),
            )
            .into_any_element()
    }
}

#[derive(IntoElement)]
struct SourceText {
    side: usize,
    row: usize,
    source: SharedString,
    line_start: usize,
    fragment_start: usize,
    visible: SharedString,
    styles: Vec<(Range<usize>, HighlightStyle)>,
}

impl RenderOnce for SourceText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state("source-selection", cx, |window, cx| {
            let handle = TextSelectionHandle::new("", cx);
            let refresh = handle.refresh_window_on_change(window, cx);
            (handle, refresh)
        });
        let handle = state.read(cx).0.clone();
        let run = window.text_style().to_run(self.visible.len());
        let layout = window
            .text_system()
            .layout_line(self.visible.clone(), FONT, &[run], None);
        let source = self.source.clone();
        let side = self.side as u64;
        handle.resolve_content_key_with(
            move |point, _| {
                let display = self.fragment_start + layout.closest_index_for_x(point.x);
                let mut byte = self.line_start;
                let mut column = 0;
                for ch in source[byte..].chars() {
                    if column >= display || ch == '\n' {
                        break;
                    }
                    column += if ch == '\t' { 4 } else { ch.len_utf8() };
                    byte += ch.len_utf8();
                }
                Some(TextSelectionContentKey::new((byte as u64) * 2 + side))
            },
            cx,
        );

        let weak = state.downgrade();
        handle.copy_with(
            move |cx| {
                let Some(state) = weak.upgrade() else {
                    return String::new();
                };
                let handle = &state.read(cx).0;
                let Some(selection) = handle.snapshot(cx) else {
                    return String::new();
                };
                if selection.anchor().entity_id() != Some(handle.entity_id()) {
                    return String::new();
                }
                let source_offset = |key: TextSelectionContentKey| {
                    (key.value() % 2 == side).then_some((key.value() / 2) as usize)
                };
                let start = selection.anchor().content_key().and_then(source_offset);
                let end = selection.cursor().content_key().and_then(source_offset);
                match (start, end) {
                    (Some(a), Some(b)) => self
                        .source
                        .get(a.min(b)..a.max(b))
                        .unwrap_or_default()
                        .to_owned(),
                    _ => String::new(),
                }
            },
            cx,
        );
        SelectableText::with_handle("source-text", handle, self.visible)
            .document_order((side << 32) + self.row as u64)
            .highlights(self.styles)
    }
}
