use gpui_kit::{
    Context, Styled, Window, WindowBackgroundAppearance, base::Root, transparent_black,
};
use objc2::{MainThreadOnly, available, rc::Retained};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSGlassEffectView, NSGlassEffectViewStyle, NSView,
    NSWindowOrderingMode, NSWorkspace,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::theme::{Palette, apply_appearance, palette};

pub fn native_view(window: &Window) -> &NSView {
    let handle = HasWindowHandle::window_handle(window).expect("GPUI window handle");
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        unreachable!("macOS uses AppKit windows");
    };
    // SAFETY: GPUI lends its live NSView on the main thread for the window borrow.
    unsafe { appkit.ns_view.cast::<NSView>().as_ref() }
}

pub fn transparency_allowed() -> bool {
    let system = NSWorkspace::sharedWorkspace();
    !system.accessibilityDisplayShouldReduceTransparency()
        && !system.accessibilityDisplayShouldIncreaseContrast()
}

fn set_material(window: &Window, enabled: bool) -> Option<Retained<NSGlassEffectView>> {
    if !enabled {
        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
        return None;
    }

    // GPUI blurs the desktop behind the window. The clear glass layer adds the
    // system's highlights below the Metal view without intercepting its input.
    window.set_background_appearance(WindowBackgroundAppearance::Blurred);
    if !available!(macos = 26.0) {
        return None;
    }
    let view = native_view(window);
    let content = view.window()?.contentView()?;
    let glass =
        NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(view.mtm()), view.frame());
    glass.setStyle(NSGlassEffectViewStyle::Clear);
    glass.setCornerRadius(16.);
    glass.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    content.addSubview_positioned_relativeTo(&glass, NSWindowOrderingMode::Below, Some(view));
    Some(glass)
}

pub fn install_material<T: 'static>(window: &mut Window, cx: &mut Context<T>) {
    // Only these windows paint their own full-size backdrop. Keep the kit's
    // default opaque surfaces for menus, dialogs and detached comparisons.
    window.defer(cx, |window, cx| {
        Root::update(window, cx, |root, _, cx| {
            root.style().background = Some(transparent_black().into());
            cx.notify();
        });
    });
    let mut enabled = palette(cx).glass;
    let mut glass = set_material(window, enabled);
    let observer = cx.observe_global_in::<Palette>(window, move |_, window, cx| {
        let next = palette(cx).glass;
        if next != enabled {
            if let Some(previous) = glass.take() {
                previous.removeFromSuperview();
            }
            glass = set_material(window, next);
            enabled = next;
        }
    });
    cx.on_release(move |_, _| drop(observer)).detach();
    cx.observe_window_activation(window, |_, window, cx| {
        if window.is_window_active() && palette(cx).transparency_allowed != transparency_allowed() {
            apply_appearance(cx);
        }
    })
    .detach();
}
