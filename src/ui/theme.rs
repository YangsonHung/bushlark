use std::rc::Rc;

use gpui_kit::component::{self, Colorize, Theme, ThemeConfig, ThemeMode};
use gpui_kit::{App, Global, Hsla, SharedString, WindowAppearance, px, rgb};
use serde_json::json;

use crate::settings::{Appearance, ColorOverrides, appearance_prefs};

#[derive(Clone, Copy)]
pub struct Palette {
    pub light: bool,
    pub ink: Hsla,
    pub muted: Hsla,
    pub chrome: Hsla,
    pub surface: Hsla,
    pub paper: Hsla,
    pub editor: EditorPalette,
    pub hover: Hsla,
    pub line: Hsla,
    pub accent: Hsla,
    pub accent_light: Hsla,
    pub primary: Hsla,
    pub primary_ink: Hsla,
    pub primary_hover: Hsla,
    pub focus: Hsla,
    pub warn: Hsla,
    pub danger: Hsla,
    pub patch_add: Hsla,
    pub patch_remove: Hsla,
    pub lanes: [Hsla; 6],
}

impl Global for Palette {}

const TEXT_CONTRAST: f32 = 4.56;

fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn luminance(color: Hsla) -> f32 {
    let linear = |channel: f32| {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    let rgb = color.to_rgb();
    0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
}

fn contrast(a: Hsla, b: Hsla) -> f32 {
    let a = luminance(a) + 0.05;
    let b = luminance(b) + 0.05;
    a.max(b) / a.min(b)
}

fn contrasting_ink(fill: Hsla) -> Hsla {
    if contrast(fill, Hsla::black()) > contrast(fill, Hsla::white()) {
        Hsla::black()
    } else {
        Hsla::white()
    }
}

fn button_hover(fill: Hsla, ink: Hsla) -> Hsla {
    let hover = fill.blend(ink.opacity(0.10));
    if contrast(hover, ink) >= TEXT_CONTRAST {
        hover
    } else {
        fill.blend(ink.invert().opacity(0.16))
    }
}

fn readable(text: Hsla, background: Hsla, strongest: Hsla) -> Hsla {
    let base = luminance(background) + 0.05;
    for step in 0..20 {
        let candidate = text.blend(strongest.opacity(step as f32 / 20.));
        let value = luminance(candidate) + 0.05;
        let ratio = if strongest == Hsla::black() {
            base / value
        } else {
            value / base
        };
        if ratio >= TEXT_CONTRAST {
            return candidate;
        }
    }
    strongest
}

#[derive(Clone, Copy)]
pub struct EditorPalette {
    pub background: Hsla,
    pub ink: Hsla,
    pub added: Hsla,
    pub removed: Hsla,
}

fn editor_colors(
    paper: Hsla,
    ink: Hsla,
    added: Hsla,
    removed: Hsla,
    strongest: Hsla,
) -> EditorPalette {
    let mut step = 0;
    loop {
        let background = paper.blend(strongest.invert().opacity(step as f32 / 20.));
        let added = readable(added, background, strongest);
        let removed = readable(removed, background, strongest);
        let inline = |status: Hsla| {
            background
                .blend(status.opacity(0.12))
                .blend(status.opacity(0.30))
        };
        let worst = [inline(added), inline(removed)]
            .into_iter()
            .min_by(|a, b| contrast(*a, strongest).total_cmp(&contrast(*b, strongest)))
            .unwrap();
        if contrast(worst, ink) >= TEXT_CONTRAST || step == 20 {
            return EditorPalette {
                background,
                ink: readable(ink, worst, strongest),
                added,
                removed,
            };
        }
        step += 1;
    }
}

impl Appearance {
    pub fn customized(self, colors: ColorOverrides) -> Palette {
        let surface = color(colors.background.unwrap_or(match self {
            Self::Dark => 0x191c21,
            Self::Light => 0xffffff,
        }));
        let strongest = contrasting_ink(surface);
        let light = strongest == Hsla::black();
        let tone = |dark, pale| if light { pale } else { dark };
        let primary = color(colors.accent.unwrap_or(tone(0x386add, 0x3464c9)));
        let primary_ink = contrasting_ink(primary);
        let tint = readable(primary, surface, strongest);
        let layer = |shade: Hsla, alpha| {
            let candidate = surface.blend(shade.opacity(alpha));
            if contrast(candidate, strongest) >= TEXT_CONTRAST {
                candidate
            } else {
                surface.blend(strongest.invert().opacity(alpha))
            }
        };
        let chrome = if light {
            layer(color(0x344466), 0.11)
        } else {
            layer(tint, 0.095)
        };
        let paper = if light {
            layer(color(0x344466), 0.04)
        } else {
            layer(color(0xd7e6ff), 0.05)
        };
        let hover = layer(strongest, if light { 0.06 } else { 0.085 });
        let accent_light = layer(tint, if light { 0.15 } else { 0.23 });

        let backdrop = [surface, chrome, paper, hover, accent_light]
            .into_iter()
            .min_by(|a, b| contrast(*a, strongest).total_cmp(&contrast(*b, strongest)))
            .unwrap();
        let text = |hex| readable(color(hex), backdrop, strongest);
        let ink = text(colors.foreground.unwrap_or(tone(0xe5e9f0, 0x212935)));
        let accent = readable(primary, backdrop, strongest);
        let added = colors.added.unwrap_or(tone(0x7ad4a6, 0x167048));
        let removed = colors.removed.unwrap_or(tone(0xff939e, 0xac2f46));
        let patch_add = text(added);
        let patch_remove = text(removed);
        let editor = editor_colors(paper, ink, color(added), color(removed), strongest);
        Palette {
            light,
            editor,
            ink,
            muted: readable(surface.blend(ink.opacity(0.69)), backdrop, strongest),
            chrome,
            surface,
            paper,
            hover,
            line: surface.blend(ink.opacity(0.15)),
            accent,
            accent_light,
            primary,
            primary_ink,
            primary_hover: button_hover(primary, primary_ink),
            focus: accent,
            warn: text(tone(0xf3bf7b, 0x86530c)),
            danger: text(tone(0xff9da5, 0xb02b42)),
            patch_add,
            patch_remove,
            lanes: [
                accent,
                text(tone(0xc8a8f7, 0x7147a2)),
                patch_add,
                text(tone(0xf2b181, 0x914710)),
                text(tone(0xeda6cc, 0x94386f)),
                text(tone(0x78cedc, 0x006370)),
            ],
        }
    }
}

pub const FONTS: [&str; 6] = [
    "",
    "Inter",
    "JetBrains Mono",
    ".SystemUIFont",
    "Menlo",
    "Avenir Next",
];

#[derive(Clone, Copy)]
pub enum Region {
    Interface,
    Launcher,
    Sidebar,
    History,
    Details,
    Diff,
}

impl Region {
    pub fn font(self, cx: &App) -> SharedString {
        let selected = appearance_prefs(cx).fonts[self as usize].as_str();
        if !selected.is_empty() && FONTS.contains(&selected) {
            return selected.to_owned().into();
        }
        match self {
            Region::Interface => ".SystemUIFont".into(),
            Region::Diff => "JetBrains Mono".into(),
            _ => Region::Interface.font(cx),
        }
    }
}

pub fn palette(cx: &App) -> Palette {
    *cx.global::<Palette>()
}

impl Palette {
    pub fn project_badge(self, hash: usize) -> (Hsla, Hsla) {
        let mut fill = self.primary;
        let hues = [0., 0.07, -0.13, 0.18, 0.39, -0.22, -0.04];
        fill.h = (fill.h + hues[hash % hues.len()]).rem_euclid(1.);
        (fill, contrasting_ink(fill))
    }

    fn config(&self) -> ThemeConfig {
        let mut config = ThemeConfig::default();
        config.mode = if self.light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        config.name = if self.light {
            "Bushlark Light"
        } else {
            "Bushlark Dark"
        }
        .into();
        config.font_size = Some(13.);
        config.mono_font_size = Some(13.);
        config.radius = Some(5);
        config.radius_lg = Some(9);
        config.shadow = Some(false);

        let token = |color: Hsla| Some(color.to_hex().into());
        let c = &mut config.colors;
        c.background = token(self.surface);
        c.foreground = token(self.ink);
        c.muted = token(self.hover);
        c.muted_foreground = token(self.muted);
        c.border = token(self.line);
        c.title_bar = token(self.chrome);
        c.sidebar = token(self.chrome);
        c.tab_bar = token(self.chrome);
        c.tab_active = token(self.paper);
        c.popover = token(self.paper);
        c.overlay = token(color(0x0d1625).opacity(if self.light { 0.18 } else { 0.42 }));
        c.input = token(self.line);
        c.caret = token(self.accent);
        c.ring = token(self.focus);
        c.link = token(self.accent);
        c.accent = token(self.hover);
        c.selection = token(self.accent_light);
        c.list_active = token(self.accent.opacity(0.18));
        c.list_active_border = token(self.focus);
        c.list_hover = token(self.hover);
        c.list_highlight_foreground = token(self.accent);
        c.scrollbar_thumb = token(self.muted.opacity(0.45));
        c.scrollbar_thumb_hover = token(self.muted);
        c.button = token(self.paper);
        c.button_hover = token(self.hover);
        c.button_active = token(self.accent_light);
        c.primary = token(self.primary);
        c.primary_hover = token(self.primary_hover);
        c.primary_active = token(self.primary_hover);
        c.primary_foreground = token(self.primary_ink);
        c.secondary = token(self.hover);
        c.secondary_active = token(self.accent_light);
        c.info = token(self.accent);
        c.info_foreground = token(contrasting_ink(self.accent));
        c.warning = token(self.warn);
        c.warning_foreground = token(contrasting_ink(self.warn));
        c.success = token(self.editor.added);
        c.success_foreground = token(contrasting_ink(self.editor.added));
        c.danger = token(self.editor.removed);
        c.danger_foreground = token(contrasting_ink(self.editor.removed));

        let danger_ink = contrasting_ink(self.danger);
        let danger_hover = button_hover(self.danger, danger_ink);
        c.button_danger = token(self.danger);
        c.button_danger_foreground = token(danger_ink);
        c.button_danger_hover = token(danger_hover);
        c.button_danger_active = token(danger_hover);

        let [function, keyword, string, number, special, ty] = self.lanes;
        config.highlight = Some(
            serde_json::from_value(json!({
                "editor.background": self.editor.background,
                "editor.foreground": self.editor.ink,
                "editor.active_line.background": self.hover,
                "editor.line_number": self.muted,
                "editor.active_line_number": self.ink,
                "editor.gutter.background": self.surface,
                "editor.invisible": self.line,
                "created": self.editor.added,
                "deleted": self.editor.removed,
                "modified": self.accent,
                "error": self.danger,
                "warning": self.warn,
                "info": self.accent,
                "success": self.editor.added,
                "hint": self.muted,
                "syntax": {
                    "comment": {"color": self.muted},
                    "comment_doc": {"color": self.muted},
                    "keyword": {"color": keyword},
                    "operator": {"color": keyword},
                    "preproc": {"color": keyword},
                    "function": {"color": function},
                    "constructor": {"color": ty},
                    "type": {"color": ty},
                    "enum": {"color": ty},
                    "property": {"color": ty},
                    "attribute": {"color": special},
                    "tag": {"color": special},
                    "variable": {"color": self.ink},
                    "variable.special": {"color": special},
                    "string": {"color": string},
                    "string.escape": {"color": special},
                    "string.regex": {"color": special},
                    "number": {"color": number},
                    "constant": {"color": number},
                    "boolean": {"color": number},
                    "punctuation": {"color": self.ink},
                    "link_uri": {"color": self.accent},
                    "title": {"color": function}
                }
            }))
            .expect("Bushlark syntax styles"),
        );
        config
    }
}

pub fn apply_appearance(cx: &mut App) {
    let p = appearance_prefs(cx);
    let palette = p.theme.customized(p.colors(p.theme));
    let mut config = palette.config();
    config.font_family = Some(Region::Interface.font(cx));
    config.mono_font_family = Some(Region::Diff.font(cx));
    component::set_locale(if p.chinese { "zh-CN" } else { "en" });
    cx.set_global(palette);
    cx.set_window_appearance(Some(if palette.light {
        WindowAppearance::Light
    } else {
        WindowAppearance::Dark
    }));
    Theme::update(cx, |theme| {
        theme.apply_config(&Rc::new(config));
        theme.notification.margins.right = px(48.);
        theme.notification.margins.top = px(128.);
    });
}
