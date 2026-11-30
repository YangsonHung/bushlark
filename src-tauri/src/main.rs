mod commands;
mod diagnostics;
mod diff_window;

use std::process::ExitCode;
use tauri::{Manager, RunEvent};

fn main() -> ExitCode {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::Desktop::default())
        .manage(diff_window::DiffPresentation::default())
        .invoke_handler(tauri::generate_handler![
            commands::open_worktree,
            commands::init_worktree,
            commands::clone_worktree,
            commands::close_worktree,
            commands::read_history_page,
            commands::read_history_refs,
            commands::read_commit_details,
            commands::read_commit_diff,
            commands::read_status,
            commands::read_diff,
            commands::stage_hunk,
            commands::rebase_action,
            commands::record_history_timing,
            diff_window::set_diff_window,
        ])
        .build(tauri::generate_context!());

    match app {
        Ok(app) => {
            app.run(|handle, event| match event {
                RunEvent::WindowEvent { label, event, .. } => {
                    diff_window::handle_window_event(handle, &label, event);
                }
                RunEvent::Exit => handle.state::<commands::Desktop>().close(),
                _ => {}
            });
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Bushlark could not start: {error}");
            ExitCode::FAILURE
        }
    }
}
