//! The FerryDrop app.
//!
//! It holds no transfer logic. It shows what `ferrydrop-core` reports, and forwards what the user
//! does.

mod commands;
mod service;

use std::process::ExitCode;

use tauri::{AppHandle, Emitter, Manager};
use tracing_subscriber::filter::LevelFilter;

use crate::service::Service;

/// The name of the event that carries everything `ferrydrop-core` reports to the window.
const CORE_EVENT: &str = "core";

/// Starts the app and returns when it is closed.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> ExitCode {
    start_logging();

    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        // This plugin must be the first one.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app);
        }));
    }
    let result = builder
        .plugin(tauri_plugin_dialog::init())
        .manage(Service::default())
        .invoke_handler(tauri::generate_handler![
            commands::load,
            commands::search,
            commands::add_device,
            commands::pick_files,
            commands::pick_folder,
            commands::send_files,
            commands::send_text,
            commands::answer,
            commands::cancel,
            commands::start_sharing,
            commands::stop_sharing,
            commands::save_settings,
            commands::show_file,
            commands::open_link,
        ])
        .run(tauri::generate_context!());

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Shows problems only when `FERRYDROP_LOG` is set, for example to `debug`.
fn start_logging() {
    let level = std::env::var("FERRYDROP_LOG")
        .ok()
        .and_then(|level| level.parse().ok())
        .unwrap_or(LevelFilter::OFF);
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .init();
}

#[cfg(desktop)]
fn show_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let result = window
        .show()
        .and_then(|()| window.unminimize())
        .and_then(|()| window.set_focus());
    if let Err(error) = result {
        tracing::warn!("cannot show the window: {error}");
    }
}

/// Forwards an event from `ferrydrop-core` to the window.
fn forward(app: &AppHandle, event: &ferrydrop_core::Event) {
    if let Err(error) = app.emit(CORE_EVENT, event) {
        tracing::warn!("the window did not get an event: {error}");
    }
}
