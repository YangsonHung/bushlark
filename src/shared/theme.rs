use gpui_kit::component::{
    self, Theme, ThemeMode,
    highlighter::{HighlightTheme, SyntaxColors},
};
use gpui_kit::{App, Hsla, SharedString, px};
use serde::Deserialize;
use std::sync::{Arc, LazyLock};

use super::{Preferences, prefs};

#[derive(Deserialize)]
pub struct Palette {
    pub id: String,
    pub name: String,
    pub light: bool,
    pub ink: Hsla,
    pub muted: Hsla,
    pub chrome: Hsla,
    pub surface: Hsla,
    pub paper: Hsla,
    pub hover: Hsla,
    pub line: Hsla,
    pub accent: Hsla,
    pub accent_light: Hsla,
    pub primary: Hsla,
    pub primary_hover: Hsla,
    pub focus: Hsla,
    pub warn: Hsla,
    pub danger: Hsla,
    pub patch_add: Hsla,
    pub patch_remove: Hsla,
    pub lanes: [Hsla; 6],
}

#[derive(Deserialize)]
pub struct EditorColors {
    pub name: String,
    light: bool,
    pub background: Hsla,
    pub foreground: Hsla,
    syntax: SyntaxColors,
}

pub static PALETTES: LazyLock<Vec<Palette>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../resources/themes.json")).expect("bundled palettes")
});
pub static EDITORS: LazyLock<Vec<EditorColors>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../resources/editor-themes.json"))
        .expect("bundled editor palettes")
});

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

impl Preferences {
    pub fn font(&self, region: Region) -> SharedString {
        let selected = self.fonts[region as usize].as_str();
        if !selected.is_empty() && FONTS.contains(&selected) {
            return selected.to_owned().into();
        }
        match region {
            Region::Interface => "Inter".into(),
            Region::Diff => "JetBrains Mono".into(),
            _ => self.font(Region::Interface),
        }
    }
}

pub fn palette(cx: &App) -> &'static Palette {
    PALETTES
        .iter()
        .find(|p| p.id == prefs(cx).theme)
        .unwrap_or(&PALETTES[0])
}

pub fn editor_colors(cx: &App) -> Option<&'static EditorColors> {
    EDITORS.iter().find(|p| p.name == prefs(cx).editor_theme)
}

pub fn apply_appearance(cx: &mut App) {
    let style = palette(cx);
    let editor = editor_colors(cx);
    let p = prefs(cx);
    let interface = p.font(Region::Interface);
    let mono = p.font(Region::Diff);
    component::set_locale(if p.chinese { "zh-CN" } else { "en" });
    Theme::change(
        if style.light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );
    Theme::update(cx, |theme| {
        theme.font_family = interface;
        theme.mono_font_family = mono;
        theme.font_size = px(13.);
        theme.mono_font_size = px(13.);
        theme.radius = px(5.);
        theme.radius_lg = px(9.);
        theme.shadow = false;
        let colors = &mut theme.colors;
        colors.foreground = style.ink;
        colors.background = style.surface;
        colors.muted = style.hover;
        colors.muted_foreground = style.muted;
        colors.popover = style.paper;
        colors.popover_foreground = style.ink;
        colors.border = style.line;
        colors.list = style.surface;
        colors.list_hover = style.hover;
        colors.list_active = style.accent_light;
        colors.accent = style.hover;
        colors.accent_foreground = style.ink;
        colors.primary = style.primary;
        colors.primary_hover = style.primary_hover;
        colors.button = style.paper;
        colors.button_hover = style.hover;
        colors.button_foreground = style.ink;
        colors.button_primary = style.primary;
        colors.button_primary_hover = style.primary_hover;
        colors.button_primary_foreground = gpui_kit::white();
        colors.link = style.accent;
        colors.input = style.line;
        colors.ring = style.focus;
        colors.selection = style.accent_light;
        if let Some(editor) = editor {
            let mut highlight = if editor.light {
                HighlightTheme::default_light()
            } else {
                HighlightTheme::default_dark()
            };
            let syntax = &mut Arc::make_mut(&mut highlight).style;
            syntax.editor_background = Some(editor.background);
            syntax.editor_foreground = Some(editor.foreground);
            syntax.syntax = editor.syntax.clone();
            theme.highlight_theme = highlight;
        }
    });
}
