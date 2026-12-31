mod input;
mod screen;

use std::{env, path::Path, sync::Arc};

use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    event_loop::{EventLoop, EventLoopSender, Msg},
    grid::{Dimensions, Scroll},
    index::Line,
    sync::FairMutex,
    tty,
};
use gpui_kit::{component::input as actions, *};

use crate::settings::language;
use crate::ui::theme::palette;
use screen::Screen;

#[derive(Clone)]
struct Events(async_channel::Sender<Event>);

impl EventListener for Events {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup if !self.0.is_empty() => return,
            Event::Wakeup
            | Event::ChildExit(_)
            | Event::Exit
            | Event::PtyWrite(_)
            | Event::ColorRequest(..)
            | Event::TextAreaSizeRequest(_) => {}
            _ => return,
        }
        let _ = self.0.try_send(event);
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        // The reader can stop without a child exit event. The grid still owns the other sender.
        self.0.close();
    }
}

pub(super) struct Terminal {
    focus: FocusHandle,
    term: Arc<FairMutex<Term<Events>>>,
    session: Result<EventLoopSender, String>,
    screen: Screen,
    scroll_lines: f32,
    marked: String,
    marked_selection: std::ops::Range<usize>,
}

impl Terminal {
    pub(super) fn new(
        root: &Path,
        shell: Option<&str>,
        command: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let screen = Screen::default();
        let (tx, rx) = async_channel::unbounded();
        let events = Events(tx);
        let term = Arc::new(FairMutex::new(Term::new(
            Default::default(),
            &screen,
            events.clone(),
        )));
        let program = shell
            .map(str::to_owned)
            .or_else(|| {
                env::var("SHELL")
                    .ok()
                    .filter(|s| Path::new(s).is_absolute())
            })
            .unwrap_or_else(|| "/bin/zsh".into());
        let args = match command {
            Some(text) => vec!["-c".into(), text],
            None => Vec::new(),
        };
        let options = tty::Options {
            shell: Some(tty::Shell::new(program, args)),
            working_directory: Some(root.to_owned()),
            env: [
                ("TERM".into(), "xterm-256color".into()),
                ("COLORTERM".into(), "truecolor".into()),
                ("TERM_PROGRAM".into(), "Bushlark".into()),
            ]
            .into(),
            ..Default::default()
        };
        let window_id = w.window_handle().window_id().as_u64();
        let session = root
            .read_dir()
            .and_then(|_| tty::new(&options, screen.window_size(), window_id))
            .and_then(|pty| EventLoop::new(term.clone(), events, pty, true, false))
            .map(|reader| {
                let sender = reader.channel();
                reader.spawn();
                sender
            })
            .map_err(|err| {
                format!(
                    "{} {err}",
                    language(cx)("Could not open terminal.", "无法打开终端。")
                )
            });

        if session.is_ok() {
            cx.spawn(async move |view, cx| {
                while let Ok(event) = rx.recv().await {
                    if view.update(cx, |this, cx| this.handle(event, cx)).is_err() {
                        return;
                    }
                }
                let _ = view.update(cx, |this, cx| this.handle(Event::Exit, cx));
            })
            .detach();
        }
        Self {
            focus: cx.focus_handle(),
            term,
            session,
            screen,
            scroll_lines: 0.,
            marked: String::new(),
            marked_selection: 0..0,
        }
    }

    pub(super) fn running(&self) -> bool {
        self.session.is_ok()
    }

    pub(super) fn clear(&mut self, cx: &mut Context<Self>) {
        let mut term = self.term.lock();
        term.selection = None;
        term.scroll_display(Scroll::Bottom);
        let grid = term.grid_mut();
        let rows = grid.cursor.point.line.0 as usize;
        if rows > 0 {
            grid.scroll_up(&(Line(0)..Line(grid.screen_lines() as i32)), rows);
            grid.cursor.point.line = Line(0);
        }
        grid.clear_history();
        cx.notify();
    }

    fn handle(&mut self, event: Event, cx: &mut Context<Self>) {
        let tr = language(cx);
        match event {
            Event::PtyWrite(text) => self.send(Msg::Input(text.into_bytes().into())),
            Event::TextAreaSizeRequest(reply) => {
                self.send(Msg::Input(
                    reply(self.screen.window_size()).into_bytes().into(),
                ));
            }
            Event::ColorRequest(index, reply) => {
                let color = screen::color(index, palette(cx)).to_rgb();
                let rgb = alacritty_terminal::vte::ansi::Rgb {
                    r: (color.r * 255.).round() as u8,
                    g: (color.g * 255.).round() as u8,
                    b: (color.b * 255.).round() as u8,
                };
                self.send(Msg::Input(reply(rgb).into_bytes().into()));
            }
            Event::ChildExit(status) => {
                let message = tr("Shell exited", "Shell 已退出");
                self.session = Err(match status.code() {
                    Some(code) => format!("{message} ({code})"),
                    None => format!("{message} ({status})"),
                });
            }
            Event::Exit if self.running() => {
                self.session = Err(tr("Session ended", "会话已结束").into())
            }
            _ => {}
        }
        cx.notify();
    }

    fn send(&self, msg: Msg) {
        if let Ok(sender) = &self.session {
            let _ = sender.send(msg);
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.send(Msg::Shutdown);
    }
}

impl Focusable for Terminal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Terminal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let colors = palette(cx);
        let status = self.session.as_ref().err().map(|message| {
            div()
                .flex_shrink_0()
                .text_color(colors.muted)
                .text_size(px(12.))
                .child(message.clone())
        });
        div()
            .id("terminal-screen")
            .test_support()
            .track_focus(&self.focus)
            .key_context("Terminal")
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .px(px(10.))
            .py(px(6.))
            .bg(colors.editor.background)
            .cursor_text()
            .on_key_down(cx.listener(Self::key_down))
            .on_action(cx.listener(|this, _: &actions::Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &actions::Paste, _, cx| this.paste_clipboard(cx)))
            .on_action(cx.listener(|this, _: &actions::SelectAll, _, cx| this.select_all(cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_scroll(cx.listener(Self::scroll))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        let focus = view.focus_handle(cx);
                        w.handle_input(&focus, ElementInputHandler::new(bounds, view.clone()), cx);
                        view.update(cx, |this, cx| this.paint(bounds, w, cx));
                    },
                )
                .flex_1()
                .min_h_0()
                .w_full(),
            )
            .children(status)
    }
}
