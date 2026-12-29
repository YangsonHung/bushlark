use std::{borrow::Cow, path::PathBuf};

use gpui_kit::{component::TitleBar, *};

use crate::pages::{Workspace, initial_size};
use crate::shared::{Settings, apply_appearance, shortcuts};

pub fn run() {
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
            include_bytes!("../../resources/fonts/Inter-Regular.otf"),
            include_bytes!("../../resources/fonts/Inter-SemiBold.otf"),
            include_bytes!("../../resources/fonts/JetBrainsMono-Regular.ttf"),
            include_bytes!("../../resources/fonts/JetBrainsMono-SemiBold.ttf"),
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
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let dimensions = initial_size(!paths.is_empty());
        let hidden =
            check || (cfg!(feature = "driver") && std::env::var_os("GPUI_KIT_DRIVER").is_some());
        let options = WindowOptions {
            show: !hidden,
            focus: !hidden,
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None, dimensions, cx,
            ))),
            window_min_size: Some(size(px(760.), px(480.))),
            ..TitleBar::window_options()
        };
        let main = gpui_kit::open_window(options, cx, move |window, cx| {
            window.set_window_title("Bushlark");
            cx.new(|cx| Workspace::new(paths, window, cx))
        });
        cx.spawn(async move |cx| match main.await {
            Ok(_) if check => {
                println!("Bushlark {} ready", env!("CARGO_PKG_VERSION"));
                cx.update(|cx| cx.quit());
            }
            Ok(_) => {}
            Err(error) => {
                eprintln!("Could not open Bushlark: {error:#}");
                std::process::exit(1);
            }
        })
        .detach();
    });
}
