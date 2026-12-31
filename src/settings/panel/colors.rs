use gpui_kit::{
    assets::IconName as Glyph,
    component::{
        Colorize, Disableable, Sizable,
        button::{Button, ButtonVariants},
        color_picker::{ColorPickerEvent, ColorPickerState},
        h_flex,
        input::{Input, InputEvent, InputState},
        popover::Popover,
        slider::Slider,
        switch::Switch,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};

use super::draft;
use crate::settings::{Appearance, ColorOverrides, Translate, appearance_prefs, language};
use crate::ui::{
    icon, label,
    theme::{
        DARK_ACCENT, DARK_ADDED, DARK_BACKGROUND, DARK_REMOVED, DARK_TEXT, Palette,
        apply_appearance, palette,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Accent,
    Background,
    Text,
    Added,
    Removed,
}

pub(super) fn keywords(tr: Translate) -> [&'static str; 14] {
    [
        tr("Theme", "主题"),
        tr("Hue", "色相"),
        tr("Saturation", "饱和度"),
        tr("Lightness", "亮度"),
        tr("Light", "亮色"),
        tr("Dark", "暗色"),
        tr("Glass in dark mode", "暗色模式下使用玻璃效果"),
        tr("Pick a color", "选取颜色"),
        tr("Hex color", "十六进制颜色"),
        Tone::Accent.label(tr),
        Tone::Background.label(tr),
        Tone::Text.label(tr),
        Tone::Added.label(tr),
        Tone::Removed.label(tr),
    ]
}

impl Tone {
    fn label(self, tr: Translate) -> &'static str {
        match self {
            Self::Accent => tr("Accent", "主题色"),
            Self::Background => tr("Background", "背景"),
            Self::Text => tr("Text", "文字"),
            Self::Added => tr("Added", "新增"),
            Self::Removed => tr("Removed", "删除"),
        }
    }

    fn slot(self, colors: &mut ColorOverrides) -> &mut Option<u32> {
        match self {
            Self::Accent => &mut colors.accent,
            Self::Background => &mut colors.background,
            Self::Text => &mut colors.foreground,
            Self::Added => &mut colors.added,
            Self::Removed => &mut colors.removed,
        }
    }

    fn value(self, cx: &App) -> u32 {
        let pref = appearance_prefs(cx);
        if let Some(value) = *self.slot(&mut pref.colors(pref.theme)) {
            return value & 0xffffff;
        }
        let p = palette(cx);
        rgb_number(match self {
            Self::Accent => p.primary,
            Self::Background => p.surface,
            Self::Text => p.ink,
            Self::Added => p.patch_add,
            Self::Removed => p.patch_remove,
        })
    }

    fn choices(self, light: bool) -> [u32; 7] {
        match (self, light) {
            (Self::Accent, true) => [
                0x3464c9, 0x6753bf, 0xa84480, 0xbe4642, 0xa25f19, 0x0a7856, 0x086d87,
            ],
            (Self::Accent, false) => [
                DARK_ACCENT,
                0x845be5,
                0xc94c95,
                0xd35151,
                0xe99a34,
                0x25ad7e,
                0x139cbd,
            ],
            (Self::Background, true) => [
                0xffffff, 0xf5f7fa, 0xf1f4fb, 0xf5f1fa, 0xf9f1ef, 0xf8f5ec, 0xecf6f3,
            ],
            (Self::Background, false) => [
                DARK_BACKGROUND,
                0x1f1f1f,
                0x2b2b2b,
                0x252a30,
                0x25252c,
                0x2b2825,
                0x212927,
            ],
            (Self::Text, true) => [
                0x131519, 0x212935, 0x203959, 0x372b50, 0x47293e, 0x41352b, 0x173a35,
            ],
            (Self::Text, false) => [
                DARK_TEXT, 0xbcbec1, 0xd8dadd, 0xe5e9f0, 0xc4cfde, 0xd8d2c8, 0xc5d5ce,
            ],
            (Self::Added, true) => [
                0x167048, 0x397021, 0x007164, 0x147380, 0x176b98, 0x41598b, 0x6050a8,
            ],
            (Self::Added, false) => [
                DARK_ADDED, 0xa5dc70, 0x51dbba, 0x54d9de, 0x57c3ff, 0x79aaff, 0xb297ff,
            ],
            (Self::Removed, true) => [
                0xac2f46, 0xb73c27, 0xa95310, 0x9a6500, 0xa4266e, 0x91318d, 0x6c458e,
            ],
            (Self::Removed, false) => [
                DARK_REMOVED,
                0xff976a,
                0xffb466,
                0xffcf6b,
                0xff8bb5,
                0xe390e3,
                0xbf9cff,
            ],
        }
    }
}

fn rgb_number(value: Hsla) -> u32 {
    let rgb = value.to_rgb();
    let channel = |v: f32| (v * 255.).round() as u32;
    channel(rgb.r) << 16 | channel(rgb.g) << 8 | channel(rgb.b)
}

fn parse_hex(value: &str) -> Option<u32> {
    let text = value.trim();
    let text = text.strip_prefix('#').unwrap_or(text);
    if text.len() != 6 || !text.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(text, 16).ok()
}

pub(super) struct Colors {
    tone: Tone,
    hex: Entity<InputState>,
    picker: Entity<ColorPickerState>,
}

impl Colors {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tone = Tone::Accent;
        let value = tone.value(cx);
        let hex = cx.new(|cx| InputState::new(window, cx).default_value(format!("#{value:06X}")));
        let picker = cx.new(|cx| ColorPickerState::new(window, cx).default_value(rgb(value)));
        cx.subscribe_in(
            &picker,
            window,
            |this, _, event: &ColorPickerEvent, w, cx| {
                if let ColorPickerEvent::Change(Some(color)) = event {
                    let value = rgb_number(*color);
                    this.change(Some(value), cx);
                    this.hex.update(cx, |input, cx| {
                        input.set_value(format!("#{value:06X}"), w, cx)
                    });
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &hex,
            window,
            |this, input, event: &InputEvent, w, cx| match event {
                InputEvent::Change => {
                    if let Some(value) = parse_hex(&input.read(cx).value()) {
                        this.change(Some(value), cx);
                        this.picker
                            .update(cx, |picker, cx| picker.set_value(rgb(value), w, cx));
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } if this.valid(cx) => this.sync(w, cx),
                _ => {}
            },
        )
        .detach();
        Self { tone, hex, picker }
    }

    pub fn valid(&self, cx: &App) -> bool {
        parse_hex(&self.hex.read(cx).value()).is_some()
    }

    fn change(&self, color: Option<u32>, cx: &mut App) {
        let pref = draft(cx);
        *self.tone.slot(pref.colors_mut(pref.theme)) = color;
        apply_appearance(cx);
    }

    fn sync(&self, w: &mut Window, cx: &mut Context<Self>) {
        let value = self.tone.value(cx);
        self.picker
            .update(cx, |picker, cx| picker.set_value(rgb(value), w, cx));
        self.hex.update(cx, |field, cx| {
            field.set_value(format!("#{value:06X}"), w, cx)
        });
        cx.notify();
    }

    fn modes(&self, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let p = palette(cx);
        let mode = appearance_prefs(cx).theme;
        let selector = h_flex()
            .rounded(px(8.))
            .p(px(3.))
            .bg(p.chrome)
            .gap(px(2.))
            .children(
                [
                    (
                        Appearance::Light,
                        "light-theme",
                        Glyph::Sun,
                        tr("Light", "亮色"),
                    ),
                    (
                        Appearance::Dark,
                        "dark-theme",
                        Glyph::Moon,
                        tr("Dark", "暗色"),
                    ),
                ]
                .into_iter()
                .map(|(next, id, glyph, title)| {
                    let selected = mode == next;
                    h_flex()
                        .id(id)
                        .role(Role::RadioButton)
                        .tab_index(0)
                        .focus_visible(|el| el.border_1().border_color(p.focus))
                        .aria_toggled(if selected {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                        .aria_label(title)
                        .cursor_pointer()
                        .h(px(26.))
                        .w(px(90.))
                        .justify_center()
                        .gap(px(6.))
                        .rounded(px(6.))
                        .text_color(if selected { p.ink } else { p.muted })
                        .when_else(
                            selected,
                            |el| el.bg(p.paper).border_1().border_color(p.line).shadow_sm(),
                            |el| el.hover(|el| el.bg(p.hover)),
                        )
                        .child(icon(glyph).size(px(14.)))
                        .child(title)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            draft(cx).theme = next;
                            apply_appearance(cx);
                            this.sync(w, cx);
                        }))
                        .test_support()
                }),
            );
        h_flex().justify_between().child(selector).child(
            Button::new("reset-theme")
                .ghost()
                .small()
                .icon(icon(Glyph::RotateCcw).size(px(13.)))
                .label(tr("Reset theme", "恢复默认配色"))
                .on_click(cx.listener(|this, _, w, cx| {
                    let pref = draft(cx);
                    *pref.colors_mut(pref.theme) = ColorOverrides::default();
                    apply_appearance(cx);
                    this.sync(w, cx);
                })),
        )
    }

    fn swatches(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let tr = language(cx);
        h_flex().w_full().gap(px(6.)).children(
            [
                (Tone::Accent, "color-accent"),
                (Tone::Background, "color-background"),
                (Tone::Text, "color-text"),
                (Tone::Added, "color-added"),
                (Tone::Removed, "color-removed"),
            ]
            .into_iter()
            .map(|(tone, id)| {
                let fill = rgb(tone.value(cx));
                let title = tone.label(tr);
                let active = self.tone == tone;
                v_flex()
                    .id(id)
                    .role(Role::RadioButton)
                    .tab_index(0)
                    .focus_visible(|el| el.rounded(px(8.)).bg(p.hover))
                    .aria_toggled(if active {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .aria_label(title)
                    .items_center()
                    .min_w_0()
                    .flex_1()
                    .gap(px(4.))
                    .cursor_pointer()
                    .child(
                        div()
                            .rounded(px(9.))
                            .p(px(2.))
                            .w_full()
                            .border_1()
                            .border_color(if active { p.focus } else { transparent_black() })
                            .hover(|el| el.border_color(p.muted))
                            .child(
                                div()
                                    .w_full()
                                    .h(px(36.))
                                    .rounded(px(6.))
                                    .bg(fill)
                                    .border_1()
                                    .border_color(p.ink.opacity(0.12)),
                            ),
                    )
                    .child(
                        label(title)
                            .text_size(px(12.))
                            .text_color(if active { p.accent } else { p.muted })
                            .when(active, |el| el.font_weight(FontWeight::SEMIBOLD)),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.tone = tone;
                        this.sync(w, cx);
                    }))
                    .test_support()
            }),
        )
    }

    fn picker_popup(&self, cx: &App) -> Popover {
        let tr = language(cx);
        let picker = self.picker.clone();
        let title = self.tone.label(tr);
        let value = rgb(self.tone.value(cx));
        Popover::new("tone-popover")
            .anchor(Anchor::BottomRight)
            .trigger(
                Button::new("tone-picker")
                    .ghost()
                    .small()
                    .accessibility_label(tr("Pick a color", "选取颜色"))
                    .tooltip(tr("Hue, saturation and lightness", "色相、饱和度和亮度"))
                    .child(
                        div()
                            .size(px(17.))
                            .rounded(px(5.))
                            .bg(value)
                            .border_1()
                            .border_color(palette(cx).line),
                    ),
            )
            .content(move |_, w, cx| {
                picker.update(cx, |state, cx| state.sync_pending_value(w, cx));
                let state = picker.read(cx);
                let sliders = state.sliders();
                let p = palette(cx);
                let hue = sliders.hue().read(cx).value().start();
                let saturation = sliders.saturation().read(cx).value().start();
                let controls = [
                    (
                        tr("Hue", "色相"),
                        sliders.hue(),
                        360.,
                        "°",
                        (0..=6)
                            .map(|i| hsla(i as f32 / 6., 0.8, 0.57, 1.))
                            .collect::<Vec<_>>(),
                    ),
                    (
                        tr("Saturation", "饱和度"),
                        sliders.saturation(),
                        100.,
                        "%",
                        vec![hsla(hue, 0., 0.56, 1.), hsla(hue, 1., 0.56, 1.)],
                    ),
                    (
                        tr("Lightness", "亮度"),
                        sliders.lightness(),
                        100.,
                        "%",
                        vec![Hsla::black(), hsla(hue, saturation, 0.5, 1.), Hsla::white()],
                    ),
                ];
                v_flex()
                    .w(px(272.))
                    .gap_2()
                    .text_size(px(12.))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .size(px(16.))
                                    .rounded(px(4.))
                                    .bg(value)
                                    .border_1()
                                    .border_color(p.line),
                            )
                            .child(label(title).font_weight(FontWeight::MEDIUM))
                            .child(div().flex_1())
                            .child(
                                label(format!("#{:06X}", rgb_number(value.into())))
                                    .text_color(p.muted),
                            ),
                    )
                    .children(
                        controls
                            .into_iter()
                            .map(|(name, slider, scale, unit, stops)| {
                                let value = slider.read(cx).value().start() * scale;
                                h_flex()
                                    .h(px(26.))
                                    .gap_2()
                                    .child(label(name).w(px(82.)).text_color(p.muted))
                                    .child(
                                        h_flex()
                                            .relative()
                                            .min_w_0()
                                            .flex_1()
                                            .child(h_flex().absolute().w_full().h(px(9.)).children(
                                                stops.windows(2).enumerate().map(|(i, pair)| {
                                                    div()
                                                        .h_full()
                                                        .flex_1()
                                                        .when(i == 0, |el| el.rounded_l(px(5.)))
                                                        .when(i + 2 == stops.len(), |el| {
                                                            el.rounded_r(px(5.))
                                                        })
                                                        .bg(linear_gradient(
                                                            90.,
                                                            linear_color_stop(pair[0], 0.),
                                                            linear_color_stop(pair[1], 1.),
                                                        ))
                                                }),
                                            ))
                                            .child(
                                                Slider::new(slider)
                                                    .accessibility_label(name)
                                                    .bg(black().opacity(0.07))
                                                    .text_color(white()),
                                            ),
                                    )
                                    .child(
                                        label(format!("{value:.0}{unit}")).w(px(35.)).text_right(),
                                    )
                            }),
                    )
            })
    }

    fn edit_color(&self, cx: &Context<Self>) -> Div {
        let tr = language(cx);
        let p = palette(cx);
        let current = self.tone.value(cx);
        let choices = self.tone.choices(p.light);
        let swatches = h_flex()
            .gap(px(6.))
            .children(choices.into_iter().enumerate().map(|(i, value)| {
                h_flex()
                    .id(("suggested-color", i))
                    .role(Role::RadioButton)
                    .tab_index(0)
                    .focus_visible(|el| el.border_color(p.ink))
                    .aria_toggled(if value == current {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .aria_label(format!("#{value:06X}"))
                    .cursor_pointer()
                    .justify_center()
                    .size(px(25.))
                    .rounded_full()
                    .border_1()
                    .border_color(if value == current {
                        p.focus
                    } else {
                        transparent_black()
                    })
                    .hover(|el| el.border_color(p.muted))
                    .child(
                        div()
                            .size(px(19.))
                            .rounded_full()
                            .bg(rgb(value))
                            .border_1()
                            .border_color(p.line),
                    )
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.change(Some(value), cx);
                        this.sync(w, cx);
                    }))
                    .test_support()
            }));
        let field = h_flex()
            .h(px(31.))
            .gap(px(4.))
            .rounded(px(7.))
            .border_1()
            .border_color(if self.valid(cx) {
                p.input_border
            } else {
                p.danger
            })
            .bg(p.paper)
            .child(self.picker_popup(cx))
            .child(
                div().w(px(89.)).font_family("JetBrains Mono").child(
                    Input::new(&self.hex)
                        .appearance(false)
                        .small()
                        .aria_label(tr("Hex color", "十六进制颜色")),
                ),
            );
        h_flex()
            .gap_2()
            .child(swatches)
            .child(div().flex_1())
            .when(!self.valid(cx), |el| {
                el.child(label("#RRGGBB").text_size(px(11.)).text_color(p.danger))
            })
            .child(field)
            .child(
                Button::new("reset-color")
                    .ghost()
                    .small()
                    .icon(icon(Glyph::RotateCcw).size(px(14.)))
                    .tooltip(tr("Reset this color", "重置此颜色"))
                    .on_click(cx.listener(|this, _, w, cx| {
                        this.change(None, cx);
                        this.sync(w, cx);
                    })),
            )
    }
}

impl Render for Colors {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(cx);
        let tr = language(cx);
        let prefs = appearance_prefs(cx);
        let blocked = !p.transparency_allowed || (prefs.theme == Appearance::Dark && p.light);
        v_flex()
            .w_full()
            .gap(if window.viewport_size().height < px(520.) {
                px(6.)
            } else {
                px(15.)
            })
            .child(self.modes(cx))
            .child(sample(p))
            .child(self.swatches(cx))
            .child(self.edit_color(cx))
            .child(
                h_flex().border_t_1().border_color(p.line).pt_3().child(
                    Switch::new("window-glass")
                        .label(tr("Glass in dark mode", "暗色模式下使用玻璃效果"))
                        .checked(!prefs.solid_window && !blocked)
                        .disabled(blocked)
                        .on_change(|enabled, _, cx| {
                            draft(cx).solid_window = !*enabled;
                            apply_appearance(cx);
                        }),
                ),
            )
    }
}

fn sample(p: Palette) -> Div {
    let files = v_flex()
        .w(relative(0.31))
        .rounded_bl(px(9.))
        .h_full()
        .bg(p.surface)
        .gap(px(3.))
        .p_2()
        .children(
            [
                ("palette.rs", p.accent),
                ("theme.rs", p.patch_add),
                ("base.css", p.patch_remove),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (file, color))| {
                h_flex()
                    .h(px(23.))
                    .px_1()
                    .gap_1()
                    .rounded(px(4.))
                    .when(i == 0, |el| el.bg(p.accent_light))
                    .text_color(color)
                    .child(icon(Glyph::FileCode).size(px(13.)))
                    .child(label(file))
            }),
        );
    let code = v_flex()
        .text_color(p.editor.ink)
        .h_full()
        .flex_1()
        .min_w_0()
        .py(px(6.))
        .text_size(px(11.5))
        .font_family("JetBrains Mono")
        .child(
            h_flex()
                .h(px(21.))
                .px_2()
                .gap_1()
                .child(label("fn").text_color(p.lanes[1]))
                .child(label("palette()").text_color(p.accent))
                .child("{"),
        )
        .children(
            [
                (p.editor.removed, "−", "#788394"),
                (p.editor.added, "+", p.primary.to_hex().as_ref()),
            ]
            .into_iter()
            .map(|(status, mark, hex)| {
                h_flex()
                    .px_2()
                    .gap_2()
                    .h(px(22.))
                    .bg(p.editor.line_background(status))
                    .child(label(mark).text_color(status))
                    .child(label(format!("  let tint = \"{hex}\";")))
            }),
        )
        .child(label("}").px_2().h(px(21.)));
    v_flex()
        .w_full()
        .rounded(px(10.))
        .overflow_hidden()
        .border_1()
        .border_color(p.line)
        .bg(p.editor.background)
        .text_size(px(12.))
        .child(
            h_flex()
                .h(px(27.))
                .px_3()
                .bg(p.chrome)
                .rounded_t(px(9.))
                .gap_2()
                .child(icon(Glyph::GitBranch).size(px(13.)).text_color(p.muted))
                .child(label("main").text_color(p.ink))
                .child(div().flex_1())
                .child(label("+1").text_color(p.patch_add))
                .child(label("−1").text_color(p.patch_remove)),
        )
        .child(h_flex().h(px(100.)).child(files).child(code))
}
