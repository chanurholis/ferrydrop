//! The other half of this code is the class `SystemPlugin`, written in Kotlin.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{
    Manager, Wry,
    ipc::Channel,
    plugin::{Builder, PluginHandle, TauriPlugin},
};

use super::{Details, Result};
use crate::opened::{self, Opened};

/// Access to the phone.
pub struct Phone(PluginHandle<Wry>);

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
struct Transferring<'a> {
    active: bool,
    title: &'a str,
}

/// Connects this code with the class in Kotlin.
pub fn init() -> TauriPlugin<Wry> {
    Builder::new("system")
        .setup(|app, api| {
            let handle =
                api.register_android_plugin("io.github.chanurholis.ferrydrop", "SystemPlugin")?;
            app.manage(Phone(handle));
            Ok(())
        })
        .build()
}

impl Phone {
    /// Asks the user for the permissions that the app needs.
    pub async fn prepare(&self) -> Result<Details> {
        Ok(self.0.run_mobile_plugin_async("prepare", ()).await?)
    }

    /// Reports everything that other apps share with this one, from now on.
    pub async fn watch(&self) -> Result<()> {
        let app = self.0.app().clone();
        let channel = Channel::new(move |message| {
            let Shared { files, text, error } = message.deserialize()?;
            opened::add(&app, Opened { files, text, error });
            Ok(())
        });
        Ok(self
            .0
            .run_mobile_plugin_async("watch", Watch { channel })
            .await?)
    }

    /// Copies files of other apps to a folder of this app, and returns the copies.
    pub async fn copy_files(&self, uris: Vec<String>) -> Result<Vec<PathBuf>> {
        let copies: Copies = self
            .0
            .run_mobile_plugin_async("copyFiles", CopyFiles { uris })
            .await?;
        Ok(copies.files)
    }

    /// Shows the received files in the app for downloads.
    pub async fn show_downloads(&self) -> Result<()> {
        Ok(self.0.run_mobile_plugin_async("showDownloads", ()).await?)
    }

    /// Keeps the phone awake. This waits for the answer, so that starting and stopping keep their
    /// order.
    pub fn set_transferring(&self, active: bool, title: &str) -> Result<()> {
        Ok(self
            .0
            .run_mobile_plugin("setTransferring", Transferring { active, title })?)
    }
}
