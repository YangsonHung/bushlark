use gpui_kit::{
    component::{WindowExt, text::TextView, v_flex},
    *,
};

use super::Projects;
use crate::settings::{Locale, appearance_prefs, language};
use crate::ui::{icons::app_icon, label, theme::palette};

pub(super) fn cycle_project(forward: bool, window: &mut Window, cx: &mut App) {
    let projects = &cx.global::<Projects>().open;
    if projects.is_empty() {
        return;
    }
    let index = projects
        .iter()
        .position(|project| project.window == window.window_handle());
    let next = match index {
        Some(index) if forward => (index + 1) % projects.len(),
        Some(index) => (index + projects.len() - 1) % projects.len(),
        None => 0,
    };
    Projects::focus(projects[next].window, cx);
}

pub(super) fn about(w: &mut Window, cx: &mut App) {
    w.open_dialog(cx, |dialog, _, cx| {
        let p = palette(cx);
        dialog.centered().w(px(318.)).child(
            v_flex()
                .py_3()
                .items_center()
                .gap_2()
                .child(app_icon(76.))
                .child(
                    label("Bushlark")
                        .text_size(px(22.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    label(format!("v{}   GPL-3.0-only", env!("CARGO_PKG_VERSION")))
                        .text_color(p.muted),
                ),
        )
    });
}

pub(super) fn guide(w: &mut Window, cx: &mut App) {
    let source = match appearance_prefs(cx).locale {
        Locale::Simplified | Locale::Traditional => {
            include_str!("../../docs/features/2026-11-30-MacOSClient/guide.zh-CN.md")
        }
        _ => include_str!("../../docs/features/2026-11-30-MacOSClient/guide.md"),
    };
    // The first two paragraphs link to repository-relative documentation.
    let body = source.split_once("## ").map_or(source, |(_, rest)| rest);
    let text: SharedString = format!("## {body}").into();
    w.open_dialog(cx, move |dialog, w, cx| {
        dialog
            .centered()
            .title(language(cx)("Workbench Guide", "工作台指南"))
            .w(px(760.).min(w.viewport_size().width - px(62.)))
            .child(
                div()
                    .id("guide")
                    .test_support()
                    .max_h(w.viewport_size().height - px(162.))
                    .overflow_y_scroll()
                    .child(TextView::markdown("workbench-guide", text.clone())),
            )
    });
}
