use std::rc::Rc;

use gpui_kit::component::{self, Colorize, Theme, ThemeConfig, ThemeMode};
use gpui_kit::{
    App, Background, Global, Hsla, SharedString, WindowAppearance, linear_color_stop,
    linear_gradient, px, rgb,
};
use serde_json::json;

use crate::settings::{Appearance, ColorOverrides, appearance_prefs};

#[derive(Clone, Copy)]
pub struct Palette {
    pub light: bool,
    pub transparency_allowed: bool,
    pub glass: bool,
    pub ink: Hsla,
    pub muted: Hsla,
    pub chrome: Hsla,
    pub surface: Hsla,
    pub paper: Hsla,
    pub editor: EditorPalette,
    pub hover: Hsla,
    pub line: Hsla,
    pub input_border: Hsla,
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

// Allow for rounding when GPUI converts theme tokens to 8-bit colors.
const TEXT_CONTRAST: f32 = 4.56;

// Keep the recommended swatches and the unmodified dark theme in sync.
pub const DARK_BACKGROUND: u32 = 0x242527;
pub const DARK_TEXT: u32 = 0xc9cdd1;
pub const DARK_ACCENT: u32 = 0x1b71e8;
pub const DARK_ADDED: u32 = 0x63d99a;
pub const DARK_REMOVED: u32 = 0xff8e86;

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
    pub modified: Hsla,
}

impl EditorPalette {
    // Match GPUI Kit's unified diff in both split view and contrast calculations.
    pub fn line_background(self, status: Hsla) -> Hsla {
        self.background.blend(status.opacity(0.12))
    }

    pub fn word_background(self, status: Hsla) -> Hsla {
        self.line_background(status).blend(status.opacity(0.30))
    }

    fn syntax_backdrop(self, strongest: Hsla) -> Hsla {
        [self.added, self.removed, self.modified]
            .map(|status| self.word_background(status))
            .into_iter()
            .min_by(|a, b| contrast(*a, strongest).total_cmp(&contrast(*b, strongest)))
            .unwrap()
    }
}

fn editor_colors(base: Hsla, ink: Hsla, changes: [Hsla; 3], strongest: Hsla) -> EditorPalette {
    let dark = strongest == Hsla::white();
    let mut step = 0;
    loop {
        let background = base.blend(strongest.invert().opacity(step as f32 / 20.));
        let [added, removed, modified] = changes.map(|status| {
            // Use a deeper shade for large areas so ordinary syntax stays distinct.
            let tint = if dark { status.darken(0.20) } else { status };
            readable(tint, background, strongest)
        });
        let mut editor = EditorPalette {
            background,
            ink,
            added,
            removed,
            modified,
        };
        let worst = editor.syntax_backdrop(strongest);
        if contrast(worst, ink) >= TEXT_CONTRAST || step == 20 {
            editor.ink = readable(ink, worst, strongest);
            return editor;
        }
        step += 1;
    }
}

impl Appearance {
    pub fn customized(self, colors: ColorOverrides) -> Palette {
        let surface = color(colors.background.unwrap_or(match self {
            Self::Dark => DARK_BACKGROUND,
            Self::Light => 0xffffff,
        }));
        let strongest = contrasting_ink(surface);
        let light = strongest == Hsla::black();
        let tone = |dark, pale| if light { pale } else { dark };
        let primary = color(colors.accent.unwrap_or(tone(DARK_ACCENT, 0x3464c9)));
        let primary_ink = contrasting_ink(primary);
        let mut tint = primary;
        if !light {
            // Use the accent hue for text without using a bright fill on every control.
            tint.l = tint.l.max(0.72);
            tint.s = (tint.s * 1.18).min(1.);
        }
        let tint = readable(tint, surface, strongest);
        let layer = |shade: Hsla, alpha| {
            let candidate = surface.blend(shade.opacity(alpha));
            if contrast(candidate, strongest) >= TEXT_CONTRAST {
                candidate
            } else {
                surface.blend(strongest.invert().opacity(alpha))
            }
        };
        // Keep the frame neutral, even when the user chooses a vivid accent.
        let (chrome, paper, hover, accent_light) = if light {
            (
                layer(color(0x344466), 0.11),
                layer(color(0x344466), 0.04),
                layer(strongest, 0.06),
                layer(tint, 0.15),
            )
        } else {
            (
                layer(Hsla::black(), 0.20),
                layer(strongest, 0.03),
                layer(strongest, 0.078),
                layer(primary, 0.32),
            )
        };

        let backdrop = [surface, chrome, paper, hover, accent_light]
            .into_iter()
            .min_by(|a, b| contrast(*a, strongest).total_cmp(&contrast(*b, strongest)))
            .unwrap();
        let text = |hex| readable(color(hex), backdrop, strongest);
        let ink = text(colors.foreground.unwrap_or(tone(DARK_TEXT, 0x212935)));
        let accent = readable(tint, backdrop, strongest);
        let added = colors.added.unwrap_or(tone(DARK_ADDED, 0x167048));
        let removed = colors.removed.unwrap_or(tone(DARK_REMOVED, 0xac2f46));
        let patch_add = text(added);
        let patch_remove = text(removed);
        let editor = editor_colors(
            if light { paper } else { surface.darken(0.10) },
            ink,
            [color(added), color(removed), accent],
            strongest,
        );
        let line = surface.blend(ink.opacity(if light { 0.15 } else { 0.14 }));
        Palette {
            light,
            transparency_allowed: false,
            glass: false,
            editor,
            ink,
            muted: readable(
                surface.blend(ink.opacity(if light { 0.69 } else { 0.74 })),
                backdrop,
                strongest,
            ),
            chrome,
            surface,
            paper,
            hover,
            line,
            input_border: surface.blend(ink.opacity(if light { 0.32 } else { 0.48 })),
            accent,
            accent_light,
            primary,
            primary_ink,
            primary_hover: button_hover(primary, primary_ink),
            focus: accent,
            warn: text(tone(0xffc665, 0x86530c)),
            danger: text(tone(0xff8796, 0xb02b42)),
            patch_add,
            patch_remove,
            lanes: [
                accent,
                text(tone(0xbf9cff, 0x7147a2)),
                patch_add,
                text(tone(0xffb466, 0x914710)),
                text(tone(0xf98ec9, 0x94386f)),
                text(tone(0x55d6d9, 0x006370)),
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
    fn glass_tints(self) -> [Hsla; 2] {
        let base = self.chrome.darken(0.35);
        let tint = base.blend(self.accent.opacity(0.085));
        [tint.opacity(0.86), base.opacity(0.82)]
    }

    pub fn window_background(self) -> Background {
        if !self.glass {
            return self.chrome.into();
        }
        let [start, end] = self.glass_tints();
        linear_gradient(
            135.,
            linear_color_stop(start, 0.),
            linear_color_stop(end, 1.),
        )
    }

    pub fn sidebar(self) -> Hsla {
        if self.glass {
            self.paper.lighten(0.27).opacity(0.40)
        } else {
            self.paper
        }
    }

    pub fn search_background(self) -> Hsla {
        self.editor.background.blend(self.warn.opacity(0.28))
    }

    pub fn launcher(mut self) -> Self {
        // The welcome window has one neutral surface. Preserve user overrides.
        if self.light || self.surface != color(DARK_BACKGROUND) {
            return self;
        }
        self.surface = color(0x2b2b2b);
        self.paper = color(0x4c5052);
        self.line = color(0x404040);
        if self.ink == color(DARK_TEXT) {
            self.ink = color(0xbbbbbb);
            self.muted = readable(color(0x787878), self.surface, Hsla::white());
        }
        self.accent_light = self.menu_selection();
        self
    }

    pub fn launcher_button_ink(self) -> Hsla {
        readable(self.ink, self.paper, contrasting_ink(self.paper))
    }

    pub fn menu_selection(self) -> Hsla {
        if !self.light && self.primary == color(DARK_ACCENT) {
            color(0x304c80)
        } else {
            self.accent_light
        }
    }

    pub fn selection_ink(self) -> Hsla {
        if self.menu_selection() == color(0x304c80) {
            color(0xdfe1e5)
        } else {
            self.ink
        }
    }

    pub fn project_frame(self) -> Background {
        if self.surface != color(DARK_BACKGROUND) {
            return self.window_background();
        }
        if self.glass {
            color(0x414345).opacity(0.94).into()
        } else {
            color(0x3d3f41).into()
        }
    }

    pub fn project_tint(self, colors: [Hsla; 2]) -> Hsla {
        let mut tint = colors[0].blend(colors[1].opacity(0.36));
        tint.s = 0.58;
        tint.l = if self.light { 0.58 } else { 0.26 };
        tint.opacity(if self.light { 0.18 } else { 0.36 })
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
        c.muted_foreground = token(if self.light {
            self.muted
        } else {
            // GPUI Kit tints dark input fields with 30% of their border color.
            let field = self.paper.blend(self.input_border.opacity(0.30));
            readable(self.muted, field, Hsla::white())
        });
        c.border = token(self.line);
        c.title_bar = token(self.chrome);
        c.sidebar = token(self.chrome);
        c.tab_bar = token(self.chrome);
        c.tab_active = token(self.paper);
        c.popover = token(self.paper);
        c.overlay = token(if self.light {
            color(0x0d1625).opacity(0.18)
        } else {
            color(0x101112).opacity(0.52)
        });
        c.input = token(if self.light {
            self.line
        } else {
            self.input_border
        });
        c.caret = token(self.accent);
        c.ring = token(self.focus);
        c.link = token(self.accent);
        c.accent = token(self.hover);
        c.selection = token(self.accent_light);
        c.list_active = token(if self.light {
            self.accent.opacity(0.18)
        } else {
            self.accent_light
        });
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
        c.switch = token(self.surface.blend(self.ink.opacity(0.48)));
        c.switch_thumb = token(self.primary_ink);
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

        let (syntax, comment) = if self.light {
            (self.lanes, self.muted)
        } else {
            let backdrop = self.editor.syntax_backdrop(Hsla::white());
            let adjust = |color| readable(color, backdrop, Hsla::white());
            (self.lanes.map(adjust), adjust(self.muted))
        };
        let [function, keyword, string, number, special, ty] = syntax;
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
                "modified": self.editor.modified,
                "error": self.danger,
                "warning": self.warn,
                "info": self.accent,
                "success": self.editor.added,
                "hint": self.muted,
                "syntax": {
                    "comment": {"color": comment},
                    "comment_doc": {"color": comment},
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
                    "variable": {"color": self.editor.ink},
                    "variable.special": {"color": special},
                    "string": {"color": string},
                    "string.escape": {"color": special},
                    "string.regex": {"color": special},
                    "number": {"color": number},
                    "constant": {"color": number},
                    "boolean": {"color": number},
                    "punctuation": {"color": self.editor.ink},
                    "link_uri": {"color": function},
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
    let mut palette = p.theme.customized(p.colors(p.theme));
    #[cfg(target_os = "macos")]
    {
        palette.transparency_allowed = super::macos::transparency_allowed();
    }
    palette.glass = palette.transparency_allowed
        && p.theme == Appearance::Dark
        && !palette.light
        && !p.solid_window;
    let mut config = palette.config();
    config.font_family = Some(Region::Interface.font(cx));
    config.mono_font_family = Some(Region::Diff.font(cx));
    component::set_locale(p.locale.code());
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

#[cfg(test)]
mod tests {
    use super::{Appearance, ColorOverrides, Hsla, Rc, Theme, contrast};

    #[test]
    fn dark_glass_stays_legible_over_a_white_window() {
        let mut p = Appearance::Dark.customized(ColorOverrides::default());
        p.glass = true;
        for tint in p.glass_tints() {
            let frame = Hsla::white().blend(tint);
            let sidebar = frame.blend(p.sidebar());
            for text in [p.ink, p.muted, p.accent] {
                assert!(contrast(text, frame) >= 4.5, "{text:?} on {frame:?}");
                assert!(contrast(text, sidebar) >= 4.5, "{text:?} on {sidebar:?}");
            }
            assert!(contrast(p.patch_add, sidebar) >= 4.5);
            assert!(contrast(p.patch_remove, sidebar) >= 4.5);
        }
    }

    #[test]
    fn dark_text_remains_readable_on_selected_rows_and_changed_words() {
        let p = Appearance::Dark.customized(ColorOverrides::default());
        for background in [p.surface, p.chrome, p.paper, p.hover, p.accent_light] {
            for text in [p.ink, p.muted, p.accent, p.patch_add, p.patch_remove] {
                assert!(
                    contrast(text, background) >= 4.5,
                    "{text:?} on {background:?}"
                );
            }
        }
        let launcher = p.launcher();
        assert!(contrast(launcher.muted, launcher.surface) >= 4.5);
        assert!(contrast(launcher.launcher_button_ink(), launcher.paper) >= 4.5);
        assert!(contrast(launcher.selection_ink(), launcher.accent_light) >= 4.5);
        assert!(contrast(p.primary_ink, p.primary) >= 4.5);
        assert!(contrast(p.editor.ink, p.search_background()) >= 4.5);

        let mut theme = Theme::default();
        theme.apply_config(&Rc::new(p.config()));
        let field = p.paper.blend(theme.input_background());
        assert!(contrast(theme.muted_foreground, field) >= 4.5);
        assert!(contrast(theme.input, p.paper) >= 3.0);

        // Each syntax color, including blue functions on blue edits, needs to stand on its own.
        let syntax = &theme.highlight_theme.style.syntax;
        for token in [
            "function",
            "keyword",
            "string",
            "number",
            "variable.special",
            "type",
            "comment",
            "variable",
        ] {
            let text = syntax.style(token).unwrap().color.unwrap();
            for status in [p.editor.added, p.editor.removed, p.editor.modified] {
                let background = p.editor.word_background(status);
                assert!(
                    contrast(text, background) >= 4.5,
                    "{token} on {background:?}"
                );
            }
        }
    }
}
