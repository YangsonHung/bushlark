use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Enter, Input},
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{SettingsPanel, draft};
use crate::settings::{appearance_prefs, language};
use crate::shortcuts::{self, Preset};
use crate::ui::{icon, label, theme::Palette, tool};

impl SettingsPanel {
    pub(super) fn keymap(&self, style: Palette, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let preset = appearance_prefs(cx).keymap;
        let selector = self.selector(
            "keymap-select",
            &Preset::ALL,
            preset,
            195.,
            cx,
            |_, value, _, cx| draft(cx).keymap = value,
        );
        let query = self.shortcut_filter.read(cx).value().trim().to_lowercase();
        let filtering = !query.is_empty();
        let mut menus = shortcuts::menu_items(cx);
        menus.push(Menu::new(tr("Changes", "变更")).items([
            MenuItem::action(tr("Commit", "提交"), shortcuts::Commit),
            MenuItem::action(tr("Amend", "修订"), shortcuts::ToggleAmend),
            MenuItem::action(
                tr("Move to Changelist", "移至更改列表"),
                shortcuts::MoveToList,
            ),
            MenuItem::action(tr("Stage File", "暂存文件"), shortcuts::AddFile),
            MenuItem::action(
                tr("Rollback Unstaged Changes", "还原未暂存改动"),
                shortcuts::Rollback,
            ),
            MenuItem::action(
                tr("Edit Commit Message…", "编辑提交说明…"),
                shortcuts::EditMessage,
            ),
        ]));
        let count = menus.len();
        let toolbar = h_flex()
            .h(px(36.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(style.line)
            .gap_1()
            .child(
                tool(
                    "keymap-expand",
                    Glyph::ChevronsUpDown,
                    tr("Expand All", "全部展开"),
                )
                .disabled(filtering)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.expanded_menus.extend(0..count);
                    cx.notify();
                })),
            )
            .child(
                tool(
                    "keymap-collapse",
                    Glyph::ChevronsDownUp,
                    tr("Collapse All", "全部折叠"),
                )
                .disabled(filtering)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.expanded_menus.clear();
                    cx.notify();
                })),
            )
            .child(div().flex_1())
            .child(
                div()
                    .on_action(|_: &Enter, _, cx| cx.stop_propagation())
                    .w(px(264.))
                    .border_1()
                    .border_color(style.input_border)
                    .rounded(px(4.))
                    .child(
                        Input::new(&self.shortcut_filter)
                            .appearance(false)
                            .small()
                            .cleanable(true)
                            .aria_label(tr("Find", "查找"))
                            .prefix(icon(Glyph::Search).size(px(15.))),
                    ),
            );
        let bindings = Keymap::new(preset.bindings());
        let installed = cx.key_bindings();
        let installed = installed.borrow();
        let mut tree = v_flex()
            .id("keymap-tree")
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(style.line)
            .overflow_y_scroll()
            .py_1()
            .px_3();
        let mut found = false;
        for (index, menu) in menus.into_iter().enumerate() {
            let group_matches = menu.name.to_lowercase().contains(&query);
            let expanded = filtering || self.expanded_menus.contains(&index);
            let mut rows = Vec::new();
            for item in menu.items {
                let MenuItem::Action {
                    name,
                    action,
                    os_action,
                    ..
                } = item
                else {
                    continue;
                };
                let keys = if os_action.is_some() {
                    &*installed
                } else {
                    &bindings
                };
                let mut shortcuts = Vec::new();
                for binding in keys.bindings_for_action(action.as_ref()) {
                    let shortcut = shortcuts::display(binding, cx);
                    if !shortcuts.contains(&shortcut) {
                        shortcuts.push(shortcut);
                    }
                }
                if shortcuts.is_empty() {
                    continue;
                }
                let text = shortcuts.join("    ");
                if !group_matches
                    && !name.to_lowercase().contains(&query)
                    && !text.to_lowercase().contains(&query)
                {
                    continue;
                }
                rows.push(
                    h_flex()
                        .h(px(25.))
                        .pl(px(44.))
                        .pr_2()
                        .gap_2()
                        .child(label(name).flex_1())
                        .child(label(text).flex_shrink_0()),
                );
            }
            if rows.is_empty() {
                continue;
            }
            found = true;
            let arrow = if expanded {
                Glyph::ChevronDown
            } else {
                Glyph::ChevronRight
            };
            tree = tree
                .child(
                    Button::new(("keymap-group", index))
                        .ghost()
                        .w_full()
                        .flex_shrink_0()
                        .h(px(25.))
                        .px_1()
                        .accessibility_label(menu.name.clone())
                        .child(
                            h_flex()
                                .w_full()
                                .gap(px(6.))
                                .child(icon(arrow).size(px(14.)))
                                .child(icon(Glyph::Folder).size(px(15.)))
                                .child(
                                    label(menu.name)
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::NORMAL),
                                ),
                        )
                        .when(!filtering, |button| {
                            button.on_click(cx.listener(move |this, _, _, cx| {
                                if !this.expanded_menus.remove(&index) {
                                    this.expanded_menus.insert(index);
                                }
                                cx.notify();
                            }))
                        }),
                )
                .when(expanded, |el| {
                    el.child(v_flex().flex_shrink_0().children(rows))
                });
        }
        if !found {
            tree = tree.child(label(tr("No matching settings", "未找到匹配的设置")).mt_3());
        }
        v_flex()
            .size_full()
            .pb_3()
            .child(h_flex().h(px(34.)).flex_shrink_0().mb_3().child(selector))
            .child(toolbar)
            .child(tree)
    }
}
