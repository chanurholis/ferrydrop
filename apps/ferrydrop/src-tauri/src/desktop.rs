//! What only exists on desktop systems: the tray icon, closing to the tray, and files that are
//! opened from a file manager.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

#[cfg(target_os = "macos")]
use tauri::RunEvent;
use tauri::{
    AppHandle, Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::{
    opened::{self, Opened},
    service::Service,
    texts::text,
};

const TRAY_ID: &str = "main";

/// Returns the files from a command line. Relative paths start at `folder`.
pub fn files_from(arguments: impl IntoIterator<Item = OsString>, folder: &Path) -> Vec<PathBuf> {
    arguments
        .into_iter()
        .skip(1)
        .filter(|argument| !argument.as_encoded_bytes().starts_with(b"-"))
        .map(|argument| folder.join(argument))
        .collect()
}

/// The app was started again. The running one takes over the files and shows its window.
pub fn started_again(app: &AppHandle, arguments: Vec<String>, folder: &str) {
    let arguments = arguments.into_iter().map(OsString::from);
    let files = files_from(arguments, Path::new(folder));
    opened::add(
        app,
        Opened {
            files,
            ..Opened::default()
        },
    );
    show_window(app);
}

/// Shows the window, also if it is minimized or closed to the tray.
pub fn show_window(app: &AppHandle) {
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

/// Adds the icon to the system tray.
pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", text("tray.open", &[]), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", text("tray.quit", &[]), true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .tooltip("FerryDrop")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "quit" => self::quit(app),
            _ => {}
        })
        // Linux does not report clicks. There, the icon always opens the menu.
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// The user closed the window. The app stays in the tray, unless the user does not want that.
pub fn close_window(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let has_tray = app.tray_by_id(TRAY_ID).is_some();
        if !has_tray || !app.state::<Service>().keeps_running().await {
            quit(&app);
            return;
        }
        let hidden = app
            .get_webview_window("main")
            .map_or(Ok(()), |window| window.hide());
        if let Err(error) = hidden {
            tracing::warn!("cannot hide the window: {error}");
        }
    });
}

/// Ends the app. Running transfers are cancelled, so that no partial files stay on the disk.
pub fn quit(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        app.state::<Service>().stop().await;
        app.exit(0);
    });
}

/// Handles what macOS reports to the app itself instead of its window.
#[cfg(target_os = "macos")]
pub fn handle_system_event(app: &AppHandle, event: RunEvent) {
    match event {
        // The user selected the icon in the Dock, or opened the app again.
        RunEvent::Reopen { .. } => show_window(app),
        RunEvent::Opened { urls } => {
            opened::add_urls(app, &urls);
            show_window(app);
        }
        // Quitting with the menu, the Dock or a logout does not use `quit`. The process ends after
        // this event, so it must wait here. If `quit` was used, there is nothing left to stop.
        RunEvent::Exit => tauri::async_runtime::block_on(app.state::<Service>().stop()),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_files_in_a_command_line() {
        let folder = std::env::temp_dir();
        let absolute = folder.join("b.txt");
        let arguments = ["ferrydrop-app", "--flag", "a.txt"]
            .map(OsString::from)
            .into_iter()
            .chain([absolute.clone().into_os_string()]);

        assert_eq!(
            files_from(arguments, &folder),
            [folder.join("a.txt"), absolute]
        );
    }
}
