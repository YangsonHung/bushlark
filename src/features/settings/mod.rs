use std::{cell::Cell, rc::Rc};

use gpui_kit::component::{
    Selectable, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    dialog::DialogFooter,
    h_flex,
    menu::{DropdownMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, *};

use crate::shared::*;

pub fn show(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let original = prefs(cx).clone();
    let panel = cx.new(|_| SettingsPanel { page: 0 });
    let saved = Rc::new(Cell::new(false));
    window.open_dialog(cx, move |dialog, _, cx| {
        let tr = language(cx);
        let original = original.clone();
        let applied = saved.clone();
        let accepted = saved.clone();
        let saved = saved.clone();
        dialog
            .title(tr("Settings", "设置"))
            .w(px(670.))
            .centered()
            .entrance(gpui_kit::component::dialog::DialogEntrance::Fade)
            .overlay_closable(false)
            .child(panel.clone())
            .on_close(move |_, _, cx| {
                if !applied.get() {
                    cx.global_mut::<Settings>().preferences = original.clone();
                    apply_appearance(cx);
                }
            })
            .on_ok(move |_, window, cx| {
                accepted.set(true);
                save_settings(window, cx);
                shortcuts::menus(cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-settings")
                            .label(tr("Cancel", "取消"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("save-settings")
                            .primary()
                            .label(tr("Apply", "应用"))
                            .on_click(move |_, window, cx| {
                                saved.set(true);
                                save_settings(window, cx);
                                shortcuts::menus(cx);
                                window.close_dialog(cx);
                            }),
                    ),
            )
    });
}

struct SettingsPanel {
    page: usize,
}

fn row(title: &'static str, element: impl IntoElement) -> Div {
    h_flex()
        .h(px(36.))
        .w_full()
        .gap_3()
        .justify_between()
        .child(label(title))
        .child(element)
}

fn dropdown(
    id: impl Into<ElementId>,
    options: Vec<(String, String)>,
    current: &str,
    change: impl Fn(&mut Preferences, String) + 'static,
) -> AnyElement {
    let text = options
        .iter()
        .find(|(key, _)| key == current)
        .unwrap_or(&options[0])
        .1
        .clone();
    let change = Rc::new(change);
    Button::new(id)
        .small()
        .w(px(192.))
        .label(text)
        .icon(icon(Glyph::ChevronDown))
        .dropdown_menu(move |mut menu, _, _| {
            for (key, name) in &options {
                let change = change.clone();
                let key = key.clone();
                menu = menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| {
                    change(&mut cx.global_mut::<Settings>().preferences, key.clone());
                    apply_appearance(cx);
                }));
            }
            menu.max_h(px(320.)).scrollable(true)
        })
        .into_any_element()
}

fn toggle(
    id: &'static str,
    text: &'static str,
    checked: bool,
    change: fn(&mut Preferences, bool),
) -> Checkbox {
    Checkbox::new(id)
        .label(text)
        .checked(checked)
        .on_change(move |value, _, cx| {
            change(&mut cx.global_mut::<Settings>().preferences, *value);
            cx.refresh_windows();
        })
}

impl Render for SettingsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = language(cx);
        let p = palette(cx);
        let s = prefs(cx);
        let side = v_flex()
            .w(px(164.))
            .h_full()
            .border_r_1()
            .border_color(p.line)
            .pr_3()
            .gap_1()
            .children(
                [
                    (Glyph::Palette, tr("Appearance", "外观")),
                    (Glyph::TextCursorInput, tr("Fonts", "字体")),
                    (Glyph::Columns2, tr("Diff", "差异")),
                    (Glyph::GitBranch, tr("Git", "版本控制")),
                    (Glyph::Languages, tr("Language", "语言")),
                ]
                .into_iter()
                .enumerate()
                .map(|(index, (glyph, title))| {
                    Button::new(("settings-page", index))
                        .ghost()
                        .selected(self.page == index)
                        .child(h_flex().w_full().gap_2().child(icon(glyph)).child(title))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.page = index;
                            cx.notify()
                        }))
                }),
            );
        let content = v_flex().flex_1().gap_3().min_w_0().h_full().px_4().pt_1();
        let content = match self.page {
            0 => content
                .child(row(
                    tr("Theme", "界面主题"),
                    dropdown(
                        "theme",
                        PALETTES
                            .iter()
                            .map(|t| (t.id.clone(), t.name.clone()))
                            .collect(),
                        &s.theme,
                        |p, value| p.theme = value,
                    ),
                ))
                .child(div().grid().grid_cols(4).gap_2().children(
                    PALETTES.iter().enumerate().map(|(i, theme)| {
                        v_flex()
                            .id(("swatch", i))
                            .rounded(px(7.))
                            .p(px(5.))
                            .gap(px(4.))
                            .border_1()
                            .border_color(if theme.id == p.id { p.focus } else { p.line })
                            .hover(|el| el.border_color(p.accent))
                            .cursor_pointer()
                            .child(
                                v_flex()
                                    .bg(theme.surface)
                                    .rounded(px(4.))
                                    .p_1()
                                    .gap_1()
                                    .child(div().bg(theme.chrome).h(px(8.)).rounded(px(2.)))
                                    .child(div().bg(theme.accent_light).h(px(8.)).rounded(px(2.)))
                                    .child(
                                        div()
                                            .bg(theme.primary)
                                            .w(relative(0.5))
                                            .h(px(8.))
                                            .rounded(px(2.)),
                                    ),
                            )
                            .child(label(theme.name.clone()).text_size(px(10.)))
                            .on_click(move |_, _, cx| {
                                cx.global_mut::<Settings>().preferences.theme = theme.id.clone();
                                apply_appearance(cx);
                            })
                    }),
                )),
            1 => content.children(
                [
                    tr("Interface", "界面"),
                    tr("Launcher", "启动页"),
                    tr("Sidebar", "侧栏"),
                    tr("Log", "提交记录"),
                    tr("Details", "提交详情"),
                    tr("Diff", "差异"),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, name)| {
                    row(
                        name,
                        dropdown(
                            ("font", i),
                            FONTS
                                .iter()
                                .map(|family| {
                                    let title = match *family {
                                        "" => tr("Default", "默认字体"),
                                        ".SystemUIFont" => tr("System", "系统字体"),
                                        f => f,
                                    };
                                    (family.to_string(), title.to_owned())
                                })
                                .collect(),
                            &s.fonts[i],
                            move |p, value| p.fonts[i] = value,
                        ),
                    )
                }),
            ),
            2 => content
                .child(row(
                    tr("Editor theme", "编辑器主题"),
                    dropdown(
                        "editor-theme",
                        std::iter::once((
                            String::new(),
                            tr("Follow appearance", "跟随界面").into(),
                        ))
                        .chain(EDITORS.iter().map(|t| (t.name.clone(), t.name.clone())))
                        .collect(),
                        &s.editor_theme,
                        |p, value| p.editor_theme = value,
                    ),
                ))
                .child(toggle(
                    "detach",
                    tr("Open in a separate window", "在独立窗口打开"),
                    s.detached,
                    |p, v| p.detached = v,
                ))
                .child(toggle(
                    "unified",
                    tr("Unified view", "单列视图"),
                    s.unified,
                    |p, v| p.unified = v,
                ))
                .child(toggle(
                    "wrap",
                    tr("Wrap long lines", "自动换行"),
                    s.wrap,
                    |p, v| p.wrap = v,
                ))
                .child(toggle(
                    "numbers",
                    tr("Show line numbers", "显示行号"),
                    !s.hide_numbers,
                    |p, v| p.hide_numbers = !v,
                ))
                .child(toggle(
                    "expand",
                    tr("Expand unchanged lines", "展开未更改行"),
                    s.expand_context,
                    |p, v| p.expand_context = v,
                )),
            3 => content
                .child(toggle(
                    "staging",
                    tr("Use the staging area", "使用暂存区提交"),
                    s.staging,
                    |p, v| p.staging = v,
                ))
                .child(toggle(
                    "bottom",
                    tr("Show log at the bottom", "在底部显示提交记录"),
                    s.bottom_log,
                    |p, v| p.bottom_log = v,
                ))
                .child(toggle(
                    "flat",
                    tr("Flatten file tree", "平铺显示文件"),
                    s.flat_files,
                    |p, v| p.flat_files = v,
                ))
                .child(toggle(
                    "author",
                    tr("Show author", "显示作者"),
                    !s.hide_author,
                    |p, v| p.hide_author = !v,
                ))
                .child(toggle(
                    "date",
                    tr("Show date", "显示日期"),
                    !s.hide_date,
                    |p, v| p.hide_date = !v,
                ))
                .child(toggle(
                    "hash",
                    tr("Show hash", "显示提交哈希"),
                    !s.hide_hash,
                    |p, v| p.hide_hash = !v,
                )),
            _ => content.child(row(
                tr("Language", "语言"),
                dropdown(
                    "locale",
                    vec![
                        ("en".into(), "English".into()),
                        ("zh".into(), "简体中文".into()),
                    ],
                    if s.chinese { "zh" } else { "en" },
                    |p, value| p.chinese = value == "zh",
                ),
            )),
        };
        h_flex()
            .h(px(323.))
            .text_size(px(13.))
            .items_start()
            .child(side)
            .child(content)
    }
}
