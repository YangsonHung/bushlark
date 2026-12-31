use gpui_kit::{App, Image, ImageFormat, IntoElement, Styled, img, px};
use serde::Deserialize;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
};

use super::theme::palette;

#[derive(Deserialize)]
struct Index {
    names: HashMap<String, String>,
    suffixes: HashMap<String, String>,
    fallback: String,
}

#[derive(Deserialize)]
struct FileIcons {
    dark: Index,
    light: Index,
    files: HashMap<String, String>,
}

static ICONS: LazyLock<FileIcons> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../resources/file-icons.json"))
        .expect("bundled file icons")
});

pub fn file_icon(path: &str, cx: &App) -> impl IntoElement + use<> {
    let index = if palette(cx).light {
        &ICONS.light
    } else {
        &ICONS.dark
    };
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let icon = index
        .names
        .get(&name)
        .or_else(|| {
            name.match_indices('.')
                .find_map(|(offset, _)| index.suffixes.get(&name[offset + 1..]))
        })
        .unwrap_or(&index.fallback);
    let source = &ICONS.files[icon];
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        source.as_bytes().to_vec(),
    )))
    .size(px(16.))
    .flex_shrink_0()
}

pub fn app_icon(size: f32) -> impl IntoElement {
    static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../resources/icons/icon.png").to_vec(),
        ))
    });
    img(LOGO.clone()).size(px(size)).flex_shrink_0()
}
