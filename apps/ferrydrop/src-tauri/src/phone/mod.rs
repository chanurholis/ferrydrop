//! What only exists on phones.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod ios;

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use ferrydrop_core::{Direction, Event, Transfer, TransferState};
use serde::Deserialize;
use tauri::{AppHandle, Manager, plugin::mobile::PluginInvokeError};

#[cfg(target_os = "android")]
pub use android::{Phone, init};
#[cfg(target_os = "ios")]
pub use ios::{Phone, init, opened};

use crate::texts::{count_files, text};

/// Why the phone did not do something.
#[derive(Debug, thiserror::Error)]
pub enum PhoneError {
    #[error("{0}")]
    System(#[from] PluginInvokeError),
    #[error("{0}")]
    App(#[from] tauri::Error),
}

type Result<T> = std::result::Result<T, PhoneError>;

/// What the app needs to know about the phone.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub device_name: String,
    pub download_dir: PathBuf,
    /// Whether the user allows the app to use the local network.
    pub may_use_network: bool,
}

/// The transfers that are running now.
#[derive(Default)]
pub struct Running(Mutex<HashSet<String>>);

impl Running {
    /// Returns whether something is transferred now, if that changed.
    fn update(&self, transfer: &Transfer) -> Option<bool> {
        // The list is always valid, even if another thread stopped while it used it.
        let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let before = !running.is_empty();
        if transfer.state.is_final() {
            running.remove(&transfer.id);
        } else if transfer.state == TransferState::Running {
            running.insert(transfer.id.clone());
        }
        let now = !running.is_empty();
        (before != now).then_some(now)
    }
}

/// Handles an event from `ferrydrop-core`. It keeps the phone awake while something is transferred.
pub fn notify(app: &AppHandle, event: &Event) {
    let Event::Transfer { transfer } = event else {
        return;
    };
    let Some(active) = app.state::<Running>().update(transfer) else {
        return;
    };
    let result = app
        .state::<Phone>()
        .set_transferring(active, &describe(transfer));
    if let Err(error) = result {
        tracing::warn!("the phone may stop this transfer when its screen is off: {error}");
    }
}

fn describe(transfer: &Transfer) -> String {
    let content = if transfer.is_text {
        text("text", &[])
    } else {
        count_files(transfer.files_total)
    };
    let key = match transfer.direction {
        Direction::Send => "transfer.send",
        Direction::Receive => "transfer.receive",
    };
    text(key, &[("content", &content), ("name", &transfer.peer)])
}

/// Deletes copies that are no longer needed.
pub fn delete_copies(app: &AppHandle, files: &[PathBuf]) {
    let Ok(cache) = app.path().app_cache_dir() else {
        return;
    };
    // Every copy has its own folder. Everything else belongs to the user.
    let folders = files
        .iter()
        .filter(|file| file.starts_with(&cache))
        .filter_map(|file| file.parent())
        .filter(|folder| *folder != cache);
    for folder in folders {
        if let Err(error) = std::fs::remove_dir_all(folder) {
            tracing::warn!("a copy was not deleted: {error}");
        }
    }
}
