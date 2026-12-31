extern crate gpui_kit as gpui;

mod settings;
mod shortcuts;
mod ui;
mod workbench;
mod workspace;

use std::{borrow::Cow, path::PathBuf};

use gpui_kit::*;

use settings::Settings;
use ui::theme::apply_appearance;

fn driver_mode() -> bool {
    cfg!(feature = "driver") && std::env::var_os("GPUI_KIT_DRIVER").is_some()
}

fn main() {
    let mut paths = std::env::args_os()
        .skip(1)
        .filter(|value| !value.to_string_lossy().starts_with("-psn_"))
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let check = paths.len() == 1 && paths[0].as_os_str() == "--check-startup";
    if paths.len() == 1 && paths[0].as_os_str() == "--version" {
        println!("Bushlark {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let application = if check {
        paths.clear();
        gpui_kit::platform::headless()
    } else {
        gpui_kit::application()
    };
    application.with_assets(assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        let fonts: [&[u8]; 4] = [
            include_bytes!("../resources/fonts/Inter-Regular.otf"),
            include_bytes!("../resources/fonts/Inter-SemiBold.otf"),
            include_bytes!("../resources/fonts/JetBrainsMono-Regular.ttf"),
            include_bytes!("../resources/fonts/JetBrainsMono-SemiBold.ttf"),
        ];
        cx.text_system()
            .add_fonts(fonts.into_iter().map(Cow::Borrowed).collect())
            .expect("bundled typefaces");
        cx.set_global(if check {
            Settings::default()
        } else {
            Settings::load()
        });
        apply_appearance(cx);
        shortcuts::bind(cx);
        workspace::start(paths, check, cx);
    });
}
