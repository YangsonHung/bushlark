mod colors;
mod keymap;
mod pages;

use std::collections::HashSet;

use gpui_kit::component::{
    Disableable, Sizable, TitleBar, WindowExt,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    h_flex,
    input::{Enter, Escape, Input, InputEvent, InputState, MoveDown, MoveUp},
    notification::Notification,
    v_flex,
};
use gpui_kit::{assets::IconName as Glyph, prelude::FluentBuilder, *};

use super::{Preferences, Preview, Settings, appearance_prefs, language, prefs};
use crate::shortcuts;
use crate::ui::{
    icon, label,
    theme::{Palette, Region, apply_appearance, palette},
};
pub(crate) use pages::Page;

#[derive(Clone, PartialEq, Action)]
#[action(namespace = bushlark, no_json)]
struct RevealPage(Page);

pub(crate) fn show(project: Option<String>, page: Option<Page>, origin: &mut Window, cx: &mut App) {
    if origin.has_active_dialog(cx) {
        return;
    }
    let settings = cx.global_mut::<Settings>();
    if settings.preview.is_some() {
        if let Some(handle) = settings.preview_window() {
            let _ = handle.update(cx, |_, window, cx| {
                if !crate::driver_mode() {
                    window.activate_window();
                }
                if let Some(page) = page {
                    window.dispatch_action(Box::new(RevealPage(page)), cx);
                }
            });
        }
        return;
    }
    // Reserve the single preview until GPUI has created the settings window.
    settings.preview = Some(Preview {
        window: None,
        draft: settings.preferences.clone(),
    });
    let display = origin.display(cx).map(|display| display.id());
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            display,
            size(px(926.), px(700.)),
            cx,
        ))),
        display_id: display,
        window_min_size: Some(size(px(720.), px(440.))),
        is_minimizable: false,
        show: !crate::driver_mode(),
        focus: !crate::driver_mode(),
        ..TitleBar::window_options()
    };
    let parent = origin.window_handle();
    let create = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| SettingsPanel::new(project, page, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(error) = create.await {
            cx.update(|cx| {
                cx.global_mut::<Settings>().preview = None;
                let _ = parent.update(cx, |_, window, cx| {
                    window.push_notification(Notification::error(error.to_string()), cx);
                });
            });
        }
    })
    .detach();
}

fn apply_settings(window: &mut Window, cx: &mut App) -> bool {
    if appearance_prefs(cx) == prefs(cx) {
        return true;
    }
    let next = appearance_prefs(cx).clone();
    let settings = cx.global_mut::<Settings>();
    let previous = std::mem::replace(&mut settings.preferences, next);
    if let Err(error) = settings.save() {
        settings.preferences = previous;
        window.push_notification(Notification::error(error.to_string()), cx);
        return false;
    }
    if previous.keymap != settings.preferences.keymap {
        shortcuts::apply_preset(cx);
    }
    cx.refresh_windows();
    true
}

fn draft(cx: &mut App) -> &mut Preferences {
    &mut cx
        .global_mut::<Settings>()
        .preview
        .as_mut()
        .expect("active settings panel")
        .draft
}

struct SettingsPanel {
    project: Option<String>,
    page: Page,
    expanded: HashSet<Page>,
    back: Vec<Page>,
    forward: Vec<Page>,
    colors: Entity<colors::Colors>,
    search: Entity<InputState>,
    shortcut_filter: Entity<InputState>,
    expanded_menus: HashSet<usize>,
}

impl SettingsPanel {
    fn new(
        project: Option<String>,
        initial: Option<Page>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(target_os = "macos")]
        crate::ui::macos::install_material(window, cx);
        let preview = cx
            .global_mut::<Settings>()
            .preview
            .as_mut()
            .expect("opening settings");
        preview.window = Some(window.window_handle());
        let page = initial
            .or(preview.draft.start_page)
            .unwrap_or(Page::General);
        cx.on_release(|_, cx| {
            cx.global_mut::<Settings>().preview = None;
            apply_appearance(cx);
            shortcuts::menus(cx);
        })
        .detach();
        let colors = cx.new(|cx| colors::Colors::new(window, cx));
        let search = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&search, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let query = input.read(cx).value().trim().to_lowercase();
                if let Some(page) =
                    Page::all().find(|p| p.title(language(cx)).to_lowercase() == query)
                {
                    this.page = page;
                }
                if query.is_empty() {
                    this.expanded.extend(this.page.parent());
                }
                cx.notify();
            }
        })
        .detach();
        let shortcut_filter = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&shortcut_filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        search.focus_handle(cx).focus(window, cx);
        Self {
            project,
            page,
            expanded: page.parent().into_iter().collect(),
            back: Vec::new(),
            forward: Vec::new(),
            colors,
            search,
            shortcut_filter,
            expanded_menus: HashSet::new(),
        }
    }

    fn navigate(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            self.back.push(self.page);
            self.forward.clear();
        }
        self.reveal(page, window, cx);
    }

    fn reveal(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.expanded.extend(page.parent());
        if !self.search.read(cx).value().is_empty() {
            self.search
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        cx.notify();
    }

    fn history(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (from, to) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        if let Some(page) = from.pop() {
            to.push(self.page);
            self.reveal(page, window, cx);
        }
    }

    fn toggle_group(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.expanded.remove(&page) {
            if self.page.parent() == Some(page) {
                self.page = page;
            }
        } else {
            self.expanded.insert(page);
        }
        cx.notify();
    }

    fn sidebar(&self, pages: &[Page], query: &str, style: Palette, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let valid = self.colors.read(cx).valid(cx);
        let active = self.page;
        let mut search = h_flex()
            .mx(px(8.))
            .mt(px(10.))
            .mb(px(9.))
            .h(px(28.))
            .flex_shrink_0()
            .rounded(px(4.))
            .when(style.glass, |field| field.bg(style.paper))
            .border_1()
            .border_color(style.input_border)
            .child(
                Input::new(&self.search)
                    .appearance(false)
                    .small()
                    .prefix(icon(Glyph::Search).size(px(15.)).text_color(style.ink))
                    .cleanable(true)
                    .aria_label(tr("Search settings", "搜索设置"))
                    .disabled(!valid),
            );
        if let Some(current) = pages.iter().position(|p| *p == active) {
            let previous = pages[(current + pages.len() - 1) % pages.len()];
            let next = pages[(current + 1) % pages.len()];
            search = search
                .capture_action(cx.listener(move |this, _: &MoveUp, _, cx| {
                    this.page = previous;
                    cx.stop_propagation();
                    cx.notify();
                }))
                .capture_action(cx.listener(move |this, _: &MoveDown, _, cx| {
                    this.page = next;
                    cx.stop_propagation();
                    cx.notify();
                }));
        }
        if !query.is_empty() {
            let found = !pages.is_empty();
            search = search.on_action(cx.listener(move |this, _: &Enter, window, cx| {
                cx.stop_propagation();
                if found {
                    this.reveal(this.page, window, cx);
                }
            }));
        }
        let tree = v_flex()
            .id("settings-tree")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(pages.iter().map(|&page| {
                let selected = active == page;
                let group = !page.children().is_empty() && query.is_empty();
                let expanded = self.expanded.contains(&page);
                let title = page.title(tr);
                let nested = page.parent().is_some() && query.is_empty();
                h_flex()
                    .w_full()
                    .h(px(25.))
                    .flex_shrink_0()
                    .when_else(
                        selected,
                        |el| el.bg(style.accent_light),
                        |el| el.hover(|el| el.bg(style.hover)),
                    )
                    .when_else(
                        group,
                        |el| {
                            let arrow = if expanded {
                                Glyph::ChevronDown
                            } else {
                                Glyph::ChevronRight
                            };
                            el.child(
                                Button::new(("settings-expand", page as usize))
                                    .custom(ButtonCustomVariant::new(cx))
                                    .with_size(px(20.))
                                    .pl(px(8.))
                                    .w(px(34.))
                                    .h(px(25.))
                                    .rounded(px(0.))
                                    .disabled(!valid)
                                    .accessibility_label(title)
                                    .icon(icon(arrow).size(px(14.)).text_color(style.ink))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_group(page, cx)
                                    })),
                            )
                        },
                        |el| el.pl(px(if nested { 52. } else { 34. })),
                    )
                    .child(
                        Button::new(("settings-page", page as usize))
                            .custom(ButtonCustomVariant::new(cx))
                            .flex_1()
                            .min_w_0()
                            .h(px(25.))
                            .px_0()
                            .rounded(px(0.))
                            .aria_selected(selected)
                            .accessibility_label(title)
                            .disabled(!valid && !selected)
                            .child(
                                label(title)
                                    .w_full()
                                    .text_size(px(13.))
                                    .when(!nested, |el| el.font_weight(FontWeight::SEMIBOLD))
                                    .text_color(style.ink),
                            )
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                if group && event.click_count() == 2 {
                                    this.toggle_group(page, cx);
                                } else {
                                    this.navigate(page, window, cx);
                                }
                            })),
                    )
            }));
        v_flex()
            .h_full()
            .w(px(236.))
            .when(style.glass, |el| el.bg(style.sidebar()))
            .flex_shrink_0()
            .border_r_1()
            .border_color(style.line)
            .child(search)
            .child(tree)
    }

    fn heading(&self, title: &'static str, style: Palette, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let valid = self.colors.read(cx).valid(cx);
        let pinned = appearance_prefs(cx).start_page == Some(self.page);
        let pin_label = if pinned {
            tr("Unpin start page", "取消固定起始页")
        } else {
            tr("Set as start page", "设为起始页")
        };
        let action = |id: &'static str, glyph: Glyph, title: &'static str| {
            Button::new(id)
                .ghost()
                .size(px(22.))
                .p_0()
                .rounded(px(4.))
                .accessibility_label(title)
                .tooltip(title)
                .child(icon(glyph).size(px(15.)))
        };
        h_flex()
            .h(px(34.))
            .flex_shrink_0()
            .gap(px(4.))
            .child(label(title).font_weight(FontWeight::SEMIBOLD).flex_1())
            .child(
                action("settings-back", Glyph::MoveLeft, tr("Back", "后退"))
                    .disabled(!valid || self.back.is_empty())
                    .on_click(cx.listener(|this, _, w, cx| this.history(false, w, cx))),
            )
            .child(
                action("settings-forward", Glyph::MoveRight, tr("Forward", "前进"))
                    .disabled(!valid || self.forward.is_empty())
                    .on_click(cx.listener(|this, _, w, cx| this.history(true, w, cx))),
            )
            .child(
                action("settings-pin", Glyph::Pin, pin_label)
                    .disabled(!valid || self.page == Page::Help)
                    .toggled(pinned)
                    .bg(if pinned {
                        style.accent_light
                    } else {
                        style.ink.opacity(0.19)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        draft(cx).start_page = (!pinned).then_some(this.page);
                        cx.notify();
                    })),
            )
    }

    fn footer(&self, style: Palette, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let valid = self.colors.read(cx).valid(cx);
        let changed = appearance_prefs(cx) != prefs(cx);
        let button = |id: &'static str, title: &'static str| {
            Button::new(id)
                .min_w(px(72.))
                .h(px(28.))
                .px(px(12.))
                .rounded(px(4.))
                .border_1()
                .border_color(style.ink.opacity(0.23))
                .accessibility_label(title)
                .child(
                    label(title)
                        .text_size(px(13.))
                        .font_weight(FontWeight::NORMAL),
                )
        };
        let secondary = if style.light {
            style.chrome
        } else {
            style.hover
        };
        let help = tr("Help", "帮助");
        h_flex()
            .h(px(51.))
            .flex_shrink_0()
            .px(px(15.))
            .gap(px(12.))
            .border_t_1()
            .border_color(style.line)
            .child(
                Button::new("settings-help")
                    .ghost()
                    .p_0()
                    .size(px(23.))
                    .rounded_full()
                    .bg(secondary)
                    .accessibility_label(help)
                    .tooltip(help)
                    .child(
                        icon(Glyph::CircleQuestionMark)
                            .size(px(23.))
                            .text_color(style.ink),
                    )
                    .disabled(!valid)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.navigate(Page::Help, window, cx)),
                    ),
            )
            .child(div().flex_1())
            .child(
                button("cancel-settings", tr("Cancel", "取消"))
                    .ghost()
                    .bg(secondary)
                    .on_click(|_, window, _| window.remove_window()),
            )
            .child(
                button("apply-settings", tr("Apply", "应用"))
                    .ghost()
                    .bg(style.surface)
                    .disabled(!valid || !changed)
                    .on_click(|_, window, cx| {
                        apply_settings(window, cx);
                    }),
            )
            .child(
                button("save-settings", tr("OK", "确定"))
                    .primary()
                    .disabled(!valid)
                    .on_click(|_, window, cx| {
                        if apply_settings(window, cx) {
                            window.remove_window();
                        }
                    }),
            )
    }
}

impl Render for SettingsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tr = language(cx);
        let style = palette(cx);
        let mut title = tr("Settings", "设置").to_owned();
        if let Some(project) = &self.project {
            title.push_str(" – ");
            title.push_str(project);
        }
        if window.window_title() != title {
            window.set_window_title(&title);
        }
        let query = self.search.read(cx).value().trim().to_lowercase();
        let pages = self.visible_pages(&query, cx);
        let empty = pages.is_empty();
        if !query.is_empty() && !pages.contains(&self.page) && !empty {
            self.page = pages[0];
        }
        let content = v_flex()
            .bg(style.surface)
            .flex_1()
            .min_w_0()
            .h_full()
            .pl(px(16.))
            .pr(px(9.))
            .when_else(
                empty,
                |el| {
                    el.pt_5()
                        .child(tr("No matching settings", "未找到匹配的设置"))
                },
                |el| {
                    el.child(self.heading(self.page.title(tr), style, cx))
                        .child(
                            v_flex()
                                .id(("settings-content", self.page as usize))
                                .mt(px(10.))
                                .pr(px(7.))
                                .flex_1()
                                .min_h_0()
                                .when(self.page != Page::Keymap, |el| el.overflow_y_scroll())
                                .child(self.content(&query, style, cx)),
                        )
                },
            );
        v_flex()
            .size_full()
            .bg(if style.glass {
                style.window_background()
            } else {
                style.surface.into()
            })
            .text_color(style.ink)
            .font_family(Region::Interface.font(cx))
            .text_size(px(13.))
            .key_context("Settings")
            .on_action(cx.listener(|this, target: &RevealPage, window, cx| {
                if this.colors.read(cx).valid(cx) {
                    this.navigate(target.0, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &shortcuts::ShowKeymap, window, cx| {
                if this.colors.read(cx).valid(cx) {
                    this.navigate(Page::Keymap, window, cx);
                }
            }))
            .on_action(|_: &shortcuts::CloseTab, window, _| window.remove_window())
            .on_action(cx.listener(|this, _: &Enter, window, cx| {
                if this.colors.read(cx).valid(cx) && apply_settings(window, cx) {
                    window.remove_window();
                }
            }))
            .on_action(|_: &Escape, window, _| window.remove_window())
            .on_action(|_: &gpui_kit::base::actions::Cancel, window, _| window.remove_window())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                match key.key.as_str() {
                    "escape" => window.remove_window(),
                    "f" if key.modifiers.platform => this.search.focus_handle(cx).focus(window, cx),
                    "enter" if this.colors.read(cx).valid(cx) && apply_settings(window, cx) => {
                        window.remove_window()
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(
                TitleBar::new()
                    .h(px(29.))
                    .pl(px(84.))
                    .pt(px(3.))
                    .border_b_0()
                    .bg(transparent_black())
                    .child(
                        label(title)
                            .text_size(px(13.))
                            .text_color(style.muted)
                            .font_weight(FontWeight::BOLD),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(&pages, &query, style, cx))
                    .child(content),
            )
            .child(self.footer(style, cx))
    }
}
