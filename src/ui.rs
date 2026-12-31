pub mod form;
pub mod icons;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod theme;

use gpui_kit::component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
    menu::PopupMenuItem,
};
use gpui_kit::{assets::IconName as Glyph, *};

use theme::{Palette, palette};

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

pub fn title_button(
    id: &'static str,
    glyph: Glyph,
    help: impl Into<SharedString>,
    p: Palette,
) -> Button {
    Button::new(id)
        .ghost()
        .with_size(px(26.))
        .size(px(30.))
        .rounded(px(5.))
        .icon(icon(glyph).size(px(19.)).text_color(p.ink))
        .tooltip(help)
}

pub fn label(text: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(text.into())
}

pub fn key_label(text: impl Into<SharedString>, cx: &App) -> Div {
    label(text).text_size(px(12.)).text_color(palette(cx).muted)
}

/// Keep the subscription on the drag view so Escape is intercepted only for this gesture.
pub fn cancel_drag_on_escape(window: WindowId, cx: &mut App) -> Subscription {
    cx.intercept_keystrokes(move |event, w, cx| {
        if event.keystroke.key == "escape"
            && w.window_handle().window_id() == window
            && cx.stop_active_drag(w)
        {
            cx.stop_propagation();
        }
    })
}

pub fn copy_text(text: impl Into<String>, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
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
