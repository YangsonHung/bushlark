use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const MAIN_WINDOW: &str = "main";
const DIFF_WINDOW: &str = "diff";
const DIFF_WINDOW_CLOSED: &str = "bushlark-diff-window-closed";

#[derive(Default)]
pub struct DiffPresentation(Mutex<Option<String>>);

#[tauri::command]
pub async fn set_diff_window(app: AppHandle, presentation_id: Option<String>) -> tauri::Result<()> {
    let (result, mut response) = tauri::async_runtime::channel(1);
    let handle = app.clone();
    // Serialize the window and presentation changes with native close events.
    app.run_on_main_thread(move || {
        let _ = result.try_send(set_presentation(&handle, presentation_id));
    })?;
    response
        .recv()
        .await
        .ok_or(tauri::Error::FailedToReceiveMessage)?
}

fn set_presentation(app: &AppHandle, presentation_id: Option<String>) -> tauri::Result<()> {
    let window = app.get_webview_window(DIFF_WINDOW);
    let Some(presentation_id) = presentation_id else {
        if let Some(window) = window {
            hide_diff(&window)?;
        }
        return Ok(());
    };

    if app.get_webview_window(MAIN_WINDOW).is_none() {
        return Err(tauri::Error::WindowNotFound);
    }
    let window = match window {
        Some(window) => window,
        None => {
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|config| config.label == DIFF_WINDOW)
                .ok_or(tauri::Error::WindowNotFound)?;
            WebviewWindowBuilder::from_config(app, config)?.build()?
        }
    };
    window.show()?;
    *app.state::<DiffPresentation>().0.lock().unwrap() = Some(presentation_id);
    if window.is_minimized()? {
        window.unminimize()?;
    }
    window.set_focus()
}

fn hide_diff(window: &WebviewWindow) -> tauri::Result<Option<String>> {
    let was_focused = window.is_focused()?;
    window.hide()?;
    let app = window.app_handle();
    let presentation_id = app.state::<DiffPresentation>().0.lock().unwrap().take();
    if was_focused
        && let Some(main) = app.get_webview_window(MAIN_WINDOW)
        && let Err(error) = main.set_focus()
    {
        eprintln!("Bushlark could not focus the main window: {error}");
    }
    Ok(presentation_id)
}

pub fn handle_window_event(app: &AppHandle, label: &str, event: WindowEvent) {
    match (label, event) {
        (DIFF_WINDOW, WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            if let Some(window) = app.get_webview_window(DIFF_WINDOW) {
                let closed = hide_diff(&window).and_then(|presentation_id| match presentation_id {
                    Some(presentation_id) => {
                        app.emit_to(MAIN_WINDOW, DIFF_WINDOW_CLOSED, presentation_id)
                    }
                    None => Ok(()),
                });
                if let Err(error) = closed {
                    eprintln!("Bushlark could not close the detached Diff window: {error}");
                }
            }
        }
        (MAIN_WINDOW, WindowEvent::Destroyed) => {
            if let Some(window) = app.get_webview_window(DIFF_WINDOW)
                && let Err(error) = window.destroy()
            {
                eprintln!("Bushlark could not dispose of the detached Diff window: {error}");
            }
        }
        _ => {}
    }
}
