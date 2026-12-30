use alacritty_terminal::{
    event::WindowSize,
    event_loop::Msg,
    grid::Dimensions,
    index::{Column, Line, Point as CellPoint, Side},
    term::{MIN_COLUMNS, MIN_SCREEN_LINES, cell::Flags, color::Colors},
    vte::ansi::{Color, CursorShape},
};
use gpui_kit::*;

use super::Terminal;
use crate::ui::theme::{Palette, palette};

const CELL_WIDTH: Pixels = px(8.);
pub(super) const LINE_HEIGHT: Pixels = px(18.);

#[derive(Clone, Copy)]
pub(super) struct Screen(Bounds<Pixels>);

impl Default for Screen {
    fn default() -> Self {
        Self(Bounds::new(
            Point::default(),
            size(CELL_WIDTH * 80., LINE_HEIGHT * 12.),
        ))
    }
}

impl Dimensions for Screen {
    fn columns(&self) -> usize {
        ((self.0.size.width / CELL_WIDTH) as usize).max(MIN_COLUMNS)
    }

    fn screen_lines(&self) -> usize {
        ((self.0.size.height / LINE_HEIGHT) as usize).max(MIN_SCREEN_LINES)
    }

    fn total_lines(&self) -> usize {
        self.screen_lines()
    }
}

impl Screen {
    pub(super) fn window_size(self) -> WindowSize {
        WindowSize {
            num_cols: self.columns() as u16,
            num_lines: self.screen_lines() as u16,
            cell_width: f32::from(CELL_WIDTH) as u16,
            cell_height: f32::from(LINE_HEIGHT) as u16,
        }
    }

    pub(super) fn cell(self, position: Point<Pixels>, offset: usize) -> (CellPoint, Side) {
        let relative = position - self.0.origin;
        let x = relative.x / CELL_WIDTH;
        let y = relative.y / LINE_HEIGHT;
        let row = (y as usize).min(self.screen_lines() - 1);
        let col = (x as usize).min(self.columns() - 1);
        let side = if x - col as f32 >= 0.5 {
            Side::Right
        } else {
            Side::Left
        };
        (
            CellPoint::new(Line(row as i32 - offset as i32), Column(col)),
            side,
        )
    }

    pub(super) fn bounds_at(self, cell: CellPoint, offset: usize) -> Bounds<Pixels> {
        let row = cell.line.0 + offset as i32;
        let origin =
            self.0.origin + point(CELL_WIDTH * cell.column.0 as f32, LINE_HEIGHT * row as f32);
        Bounds::new(origin, size(CELL_WIDTH, LINE_HEIGHT))
    }
}

pub(super) fn color(index: usize, p: Palette) -> Hsla {
    match index {
        0..=15 => {
            let ansi = [
                if p.light { p.ink } else { p.editor.background },
                p.danger,
                p.patch_add,
                p.warn,
                p.accent,
                p.lanes[1],
                p.lanes[5],
                if p.light { p.muted } else { p.ink },
            ];
            match index {
                8 => p.muted,
                9..=15 => ansi[index - 8].blend(p.ink.opacity(0.20)),
                _ => ansi[index],
            }
        }
        16..=231 => {
            let value = index - 16;
            let channel = |n: usize| [0, 95, 135, 175, 215, 255][n % 6];
            rgb(u32::from_be_bytes([
                0,
                channel(value / 36),
                channel(value / 6),
                channel(value),
            ]))
            .into()
        }
        232..=255 => rgb((8 + (index as u32 - 232) * 10) * 0x010101).into(),
        257 => p.editor.background,
        258 => p.accent,
        _ => p.editor.ink,
    }
}

fn resolve(value: Color, overrides: &Colors, p: Palette) -> Hsla {
    let index = match value {
        Color::Spec(c) => return rgb(u32::from_be_bytes([0, c.r, c.g, c.b])).into(),
        Color::Named(name) => name as usize,
        Color::Indexed(index) => index as usize,
    };
    match overrides[index] {
        Some(c) => rgb(u32::from_be_bytes([0, c.r, c.g, c.b])).into(),
        None => color(index, p),
    }
}

struct Run {
    bounds: Bounds<Pixels>,
    text: String,
    fg: Hsla,
    bg: Hsla,
    flags: Flags,
}

impl Terminal {
    pub(super) fn paint(&mut self, bounds: Bounds<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        let p = palette(cx);
        let mut term = self.term.lock();
        self.screen = Screen(bounds);
        if term.columns() != self.screen.columns()
            || term.screen_lines() != self.screen.screen_lines()
        {
            term.resize(self.screen);
            self.send(Msg::Resize(self.screen.window_size()));
        }
        let content = term.renderable_content();
        let cursor = self
            .screen
            .bounds_at(content.cursor.point, content.display_offset);
        let show_cursor = self.running()
            && content.cursor.shape != CursorShape::Hidden
            && self.focus.is_focused(w)
            && cursor.top() < bounds.bottom();
        let mut runs: Vec<Run> = Vec::new();
        for cell in content.display_iter {
            let flags = cell.flags;
            if flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            let mut fg = resolve(cell.fg, content.colors, p);
            let mut bg = resolve(cell.bg, content.colors, p);
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if flags.contains(Flags::DIM) {
                fg = bg.blend(fg.opacity(0.65));
            }
            if content.selection.is_some_and(|range| {
                range.contains_cell(&cell, content.cursor.point, CursorShape::Beam)
            }) {
                bg = p.accent_light;
                fg = p.ink;
            }
            let c = if flags.contains(Flags::HIDDEN) || cell.c.is_control() {
                ' '
            } else {
                cell.c
            };
            if c == ' ' && bg == p.editor.background && !flags.intersects(Flags::ALL_UNDERLINES) {
                continue;
            }
            let mut bounds = self.screen.bounds_at(cell.point, content.display_offset);
            if flags.contains(Flags::WIDE_CHAR) {
                bounds.size.width *= 2.;
            }
            if let Some(run) = runs.last_mut()
                && run.bounds.top() == bounds.top()
                && run.bounds.right() == bounds.left()
                && run.flags == flags
                && run.fg == fg
                && run.bg == bg
                && !flags.contains(Flags::WIDE_CHAR)
            {
                run.text.push(c);
                run.bounds.size.width += CELL_WIDTH;
            } else {
                runs.push(Run {
                    bounds,
                    fg,
                    bg,
                    text: c.to_string(),
                    flags,
                });
            }
            if let Some(extra) = cell.zerowidth()
                && !flags.contains(Flags::HIDDEN)
            {
                runs.last_mut().unwrap().text.extend(extra);
            }
        }
        drop(term);

        let mut face = font("JetBrains Mono");
        face.features = FontFeatures::disable_ligatures();
        if show_cursor && !self.marked.is_empty() {
            let text = self.marked.replace(['\n', '\r'], " ");
            runs.push(Run {
                bounds: cursor,
                text,
                fg: p.ink,
                bg: p.editor.background,
                flags: Flags::UNDERLINE,
            });
        }
        for run in runs {
            if run.bg != p.editor.background {
                w.paint_quad(fill(run.bounds, run.bg));
            }
            let mut font = face.clone();
            if run.flags.contains(Flags::BOLD) {
                font.weight = FontWeight::SEMIBOLD;
            }
            if run.flags.contains(Flags::ITALIC) {
                font.style = FontStyle::Italic;
            }
            let style = TextRun {
                len: run.text.len(),
                font,
                color: run.fg,
                underline: run
                    .flags
                    .intersects(Flags::ALL_UNDERLINES)
                    .then_some(UnderlineStyle {
                        thickness: px(1.),
                        ..Default::default()
                    }),
                ..Default::default()
            };
            let line =
                w.text_system()
                    .shape_line(run.text.into(), px(13.), &[style], Some(CELL_WIDTH));
            let _ = line.paint(run.bounds.origin, LINE_HEIGHT, TextAlign::Left, None, w, cx);
        }
        if show_cursor {
            w.paint_quad(fill(
                Bounds::new(cursor.origin, size(px(2.), LINE_HEIGHT)),
                p.accent,
            ));
        }
    }
}
