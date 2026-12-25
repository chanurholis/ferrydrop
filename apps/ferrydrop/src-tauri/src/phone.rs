//! What only exists on phones. The other half is the class `SystemPlugin`, written in Kotlin.

use std::{collections::HashSet, path::PathBuf, sync::Mutex};

use ferrydrop_core::{Direction, Event, TransferState};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Manager, Wry,
    ipc::Channel,
    plugin::{Builder, PluginHandle, TauriPlugin, mobile::PluginInvokeError},
};

use crate::{
    opened::{self, Opened},
    texts::{count_files, text},
};

type Result<T> = std::result::Result<T, PluginInvokeError>;

/// Access to the phone.
pub struct Phone {
    handle: PluginHandle<Wry>,
    /// The transfers that are running now.
    running: Mutex<HashSet<String>>,
}

/// What the app needs to know about the phone.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub device_name: String,
    pub download_dir: PathBuf,
    /// Whether the user allows the app to use the local network.
    pub may_use_network: bool,
}

/// Something that another app shared with this one.
#[derive(Debug, Deserialize)]
struct Shared {
    #[serde(default)]
    files: Vec<PathBuf>,
    text: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
struct Watch {
    channel: Channel,
}

#[derive(Serialize)]
struct CopyFiles {
    uris: Vec<String>,
}

#[derive(Deserialize)]
struct Copies {
    files: Vec<PathBuf>,
}

#[derive(Serialize)]
struct Transferring {
    active: bool,
    title: String,
}

/// Connects this code with the class for the phone.
pub fn init() -> TauriPlugin<Wry> {
    Builder::new("system")
        .setup(|app, api| {
            let handle =
                api.register_android_plugin("io.github.chanurholis.ferrydrop", "SystemPlugin")?;
            app.manage(Phone {
                handle,
                running: Mutex::default(),
            });
            Ok(())
        })
        .build()
}

impl Phone {
    /// Asks the user for the permissions that the app needs.
    pub async fn prepare(&self) -> Result<Details> {
        self.handle.run_mobile_plugin_async("prepare", ()).await
    }

    /// Reports everything that other apps share with this one, from now on.
    pub async fn watch(&self) -> Result<()> {
        let app = self.handle.app().clone();
        let channel = Channel::new(move |message| {
            let Shared { files, text, error } = message.deserialize()?;
            opened::add(&app, Opened { files, text, error });
            Ok(())
        });
        self.handle
            .run_mobile_plugin_async("watch", Watch { channel })
            .await
    }

    /// Copies files of other apps to a folder of this app, and returns the copies.
    pub async fn copy_files(&self, uris: Vec<String>) -> Result<Vec<PathBuf>> {
        let copies: Copies = self
            .handle
            .run_mobile_plugin_async("copyFiles", CopyFiles { uris })
            .await?;
        Ok(copies.files)
    }

    /// Shows the received files in the app for downloads.
    pub async fn show_downloads(&self) -> Result<()> {
        self.handle
            .run_mobile_plugin_async("showDownloads", ())
            .await
    }

    /// Keeps the phone awake as long as something is transferred.
    fn update(&self, event: &Event) -> Result<()> {
        let Event::Transfer { transfer } = event else {
            return Ok(());
        };
        let active = {
            // The list is always valid, even if another thread stopped while it used it.
            let mut running = self
                .running
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let before = !running.is_empty();
            if transfer.state.is_final() {
                running.remove(&transfer.id);
            } else if transfer.state == TransferState::Running {
                running.insert(transfer.id.clone());
            }
            let now = !running.is_empty();
            if before == now {
                return Ok(());
            }
            now
        };

        let content = if transfer.is_text {
            text("text", &[])
        } else {
            count_files(transfer.files_total)
        };
        let key = match transfer.direction {
            Direction::Send => "transfer.send",
            Direction::Receive => "transfer.receive",
        };
        let title = text(key, &[("content", &content), ("name", &transfer.peer)]);
        // This waits for the answer, so that starting and stopping keep their order.
        self.handle
            .run_mobile_plugin("setTransferring", Transferring { active, title })
    }
}

/// Handles an event from `ferrydrop-core`.
pub fn notify(app: &AppHandle, event: &Event) {
    if let Err(error) = app.state::<Phone>().update(event) {
        tracing::warn!("the phone may stop this transfer when its screen is off: {error}");
    }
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
        .filter_map(|file| file.parent());
    for folder in folders {
        if let Err(error) = std::fs::remove_dir_all(folder) {
            tracing::warn!("a copy was not deleted: {error}");
        }
    }
}
