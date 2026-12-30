use std::ops::Range;

use alacritty_terminal::{
    event_loop::Msg,
    grid::{Dimensions, Scroll},
    index::{Column, Point as CellPoint, Side},
    selection::{Selection, SelectionType},
    term::TermMode,
};
use gpui_kit::*;

use super::{Terminal, screen::LINE_HEIGHT};
use crate::ui::copy_text;

impl Terminal {
    fn input(&mut self, text: String, cx: &mut Context<Self>) {
        if text.is_empty() || !self.running() {
            return;
        }
        let mut term = self.term.lock();
        term.selection = None;
        term.scroll_display(Scroll::Bottom);
        self.send(Msg::Input(text.into_bytes().into()));
        cx.notify();
    }

    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if modifiers.platform {
            match key {
                "c" => self.copy(cx),
                "v" => self.paste_clipboard(cx),
                "a" => self.select_all(cx),
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        let mode = *self.term.lock().mode();
        let text = match key {
            "enter" => "\r".to_owned(),
            "tab" if modifiers.shift => "\x1b[Z".to_owned(),
            "tab" => "\t".to_owned(),
            "escape" => "\x1b".to_owned(),
            "backspace" if modifiers.alt => "\x1b\x7f".to_owned(),
            "backspace" => "\x7f".to_owned(),
            "delete" => "\x1b[3~".to_owned(),
            "pageup" => "\x1b[5~".to_owned(),
            "pagedown" => "\x1b[6~".to_owned(),
            "left" | "right" | "up" | "down" | "home" | "end" => {
                let code = match key {
                    "up" => 'A',
                    "down" => 'B',
                    "right" => 'C',
                    "left" => 'D',
                    "home" => 'H',
                    _ => 'F',
                };
                let modifier = 1
                    + u8::from(modifiers.shift)
                    + 2 * u8::from(modifiers.alt)
                    + 4 * u8::from(modifiers.control);
                if modifier > 1 {
                    format!("\x1b[1;{modifier}{code}")
                } else if mode.contains(TermMode::APP_CURSOR) {
                    format!("\x1bO{code}")
                } else {
                    format!("\x1b[{code}")
                }
            }
            "space" if modifiers.control => "\0".to_owned(),
            _ if modifiers.control && key.len() == 1 => {
                let byte = key.as_bytes()[0].to_ascii_uppercase();
                if !(b'@'..=b'_').contains(&byte) {
                    return;
                }
                char::from(byte & 0x1f).to_string()
            }
            // Let the platform input handler commit printable characters, including IME text.
            _ => return,
        };
        self.input(text, cx);
        cx.stop_propagation();
    }

    pub(super) fn copy(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.term.lock().selection_to_string() {
            copy_text(text, cx);
        }
    }

    pub(super) fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = cx.read_from_clipboard() {
            self.paste_item(item, cx);
        }
    }

    fn paste_item(&mut self, item: ClipboardItem, cx: &mut Context<Self>) {
        let Some(text) = item.text() else { return };
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
        text.retain(|c| !c.is_control() || matches!(c, '\n' | '\t'));
        let text = if bracketed {
            format!("\x1b[200~{text}\x1b[201~")
        } else {
            text.replace(['\n', '\t'], " ")
        };
        self.input(text, cx);
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        let mut term = self.term.lock();
        let start = CellPoint::new(term.topmost_line(), Column(0));
        let end = CellPoint::new(term.bottommost_line(), term.last_column());
        let mut selection = Selection::new(SelectionType::Simple, start, Side::Left);
        selection.update(end, Side::Right);
        term.selection = Some(selection);
        cx.notify();
    }

    pub(super) fn mouse_down(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(w, cx);
        let mut term = self.term.lock();
        let (point, side) = self.screen.cell(e.position, term.grid().display_offset());
        let kind = match e.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        term.selection = Some(Selection::new(kind, point, side));
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn mouse_move(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if e.dragging() {
            let mut term = self.term.lock();
            let (point, side) = self.screen.cell(e.position, term.grid().display_offset());
            if let Some(selection) = &mut term.selection {
                selection.update(point, side);
                cx.notify();
            }
        }
    }

    pub(super) fn scroll(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.scroll_lines += e.delta.pixel_delta(LINE_HEIGHT).y / LINE_HEIGHT;
        let lines = self.scroll_lines as i32;
        if lines != 0 {
            self.scroll_lines -= lines as f32;
            self.term.lock().scroll_display(Scroll::Delta(lines));
            cx.notify();
        }
    }
}

impl EntityInputHandler for Terminal {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let utf16 = self.marked.encode_utf16().collect::<Vec<_>>();
        String::from_utf16(utf16.get(range)?).ok()
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.marked_selection.clone(),
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked.clear();
        self.marked_selection = 0..0;
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, _: &mut Window, cx: &mut Context<Self>) {
        self.paste_item(item, cx);
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.unmark_text(w, cx);
        self.input(text.chars().filter(|c| !c.is_control()).collect(), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = text.to_owned();
        let end = text.encode_utf16().count();
        self.marked_selection = selection.unwrap_or(end..end);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let term = self.term.lock();
        Some(
            self.screen
                .bounds_at(term.grid().cursor.point, term.grid().display_offset()),
        )
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
