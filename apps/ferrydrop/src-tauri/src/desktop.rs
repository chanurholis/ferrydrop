//! What only exists on desktop systems: the tray icon, closing to the tray, and files that are
//! opened from a file manager.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Mutex,
};

use tauri::{
    AppHandle, Emitter, Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::{service::Service, texts::text};

const TRAY_ID: &str = "main";

/// Tells the window that a file manager opened files with this app.
const OPENED_EVENT: &str = "opened";

/// Files that were opened with this app, until the window takes them.
#[derive(Default)]
pub struct OpenedFiles(Mutex<Vec<PathBuf>>);

impl OpenedFiles {
    /// Adds the files from the command line. Relative paths start at `folder`.
    pub fn add(&self, arguments: impl IntoIterator<Item = OsString>, folder: &Path) {
        let paths = arguments
            .into_iter()
            .skip(1)
            .filter(|argument| !argument.as_encoded_bytes().starts_with(b"-"))
            .map(|argument| folder.join(argument));
        self.lock().extend(paths);
    }

    /// Returns the files and forgets them.
    pub fn take(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self.lock())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<PathBuf>> {
        // The list is always valid, even if another thread stopped while it used it.
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// The app was started again. The running one takes over the files and shows its window.
pub fn started_again(app: &AppHandle, arguments: Vec<String>, folder: &str) {
    let opened = app.state::<OpenedFiles>();
    opened.add(arguments.into_iter().map(OsString::from), Path::new(folder));
    if let Err(error) = app.emit(OPENED_EVENT, ()) {
        tracing::warn!("the window was not told about opened files: {error}");
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opened_files_are_taken_once() {
        let opened = OpenedFiles::default();
        let folder = std::env::temp_dir();
        let absolute = folder.join("b.txt");
        let arguments = ["ferrydrop-app", "--flag", "a.txt"]
            .map(OsString::from)
            .into_iter()
            .chain([absolute.clone().into_os_string()]);

        opened.add(arguments, &folder);

        assert_eq!(opened.take(), [folder.join("a.txt"), absolute]);
        assert!(opened.take().is_empty());
    }
}
