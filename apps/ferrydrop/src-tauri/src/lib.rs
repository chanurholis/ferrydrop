//! The FerryDrop app.
//!
//! It holds no transfer logic. It shows what `ferrydrop-core` reports, and forwards what the user
//! does.

#![cfg_attr(
    mobile,
    allow(unsafe_code, reason = "Tauri adds it to start the app on phones")
)]

mod commands;
#[cfg(desktop)]
mod desktop;
#[cfg(desktop)]
mod notifications;
mod opened;
#[cfg(mobile)]
mod phone;
mod service;
#[cfg(target_os = "macos")]
mod share_sheet;
mod texts;

use std::process::ExitCode;

#[cfg(desktop)]
use tauri::Manager;
use tauri::{AppHandle, Emitter};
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
        let folder = std::env::current_dir().unwrap_or_default();
        let files = desktop::files_from(std::env::args_os(), &folder);
        // This plugin must be the first one.
        builder = builder
            .plugin(tauri_plugin_single_instance::init(
                |app, arguments, folder| {
                    desktop::started_again(app, arguments, &folder);
                },
            ))
            .manage(notifications::ShownOffers::default())
            .manage(opened::Inbox::with_files(files))
            .setup(|app| {
                notifications::prepare(app.handle());
                if let Err(error) = desktop::create_tray(app.handle()) {
                    tracing::warn!("there is no tray icon: {error}");
                }
                Ok(())
            })
            .on_window_event(|window, event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    desktop::close_window(window.app_handle());
                }
            });
    }
    #[cfg(mobile)]
    {
        builder = builder
            .plugin(phone::init())
            .manage(phone::Running::default())
            .manage(opened::Inbox::default());
    }
    let result = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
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
            commands::trust_device,
            commands::distrust_device,
            commands::start_sharing,
            commands::stop_sharing,
            commands::open_share_sheet,
            commands::save_settings,
            commands::show_file,
            commands::open_link,
            commands::take_opened,
            commands::forget_files,
        ])
        .build(tauri::generate_context!());

    match result {
        Ok(app) => {
            app.run(|_app, _event| {
                #[cfg(target_os = "ios")]
                if let tauri::RunEvent::Opened { urls } = _event {
                    phone::opened(_app, urls);
                }
                #[cfg(target_os = "macos")]
                desktop::handle_system_event(_app, _event);
            });
            ExitCode::SUCCESS
        }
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

/// Handles an event from `ferrydrop-core`.
fn forward(app: &AppHandle, event: &ferrydrop_core::Event) {
    emit(app, event);
    #[cfg(desktop)]
    notifications::notify(app, event);
    #[cfg(mobile)]
    phone::notify(app, event);
}

/// Gives an event to the window.
fn emit(app: &AppHandle, event: &ferrydrop_core::Event) {
    if let Err(error) = app.emit(CORE_EVENT, event) {
        tracing::warn!("the window did not get an event: {error}");
    }
}
