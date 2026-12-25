//! iOS needs no permission before the app starts. It asks the user itself when the app uses the
//! network.

use std::path::PathBuf;

use objc2::{MainThreadMarker, rc::Retained};
use objc2_foundation::{NSString, NSURL};
use objc2_ui_kit::UIApplication;
use tauri::{
    AppHandle, Manager, Url, Wry,
    plugin::{Builder, TauriPlugin},
};
use tauri_plugin_opener::OpenerExt;

use super::{Details, Result};
use crate::opened::{self, Opened};

/// Access to the phone.
pub struct Phone(AppHandle);

/// Makes the phone available to the commands.
pub fn init() -> TauriPlugin<Wry> {
    Builder::new("system")
        .setup(|app, _| {
            app.manage(Phone(app.clone()));
            Ok(())
        })
        .build()
}

impl Phone {
    /// Finds the folder that the user can see in the app Files.
    pub async fn prepare(&self) -> Result<Details> {
        Ok(Details {
            // iOS does not tell apps the real name.
            device_name: "iPhone".to_owned(),
            download_dir: self.0.path().document_dir()?,
            may_use_network: true,
        })
    }

    /// iOS reports opened files without being asked.
    pub async fn watch(&self) -> Result<()> {
        Ok(())
    }

    /// The file dialog of iOS already returns copies.
    pub async fn copy_files(&self, uris: Vec<String>) -> Result<Vec<PathBuf>> {
        Ok(to_paths(uris.iter().filter_map(|uri| Url::parse(uri).ok())))
    }

    /// Shows the received files in the app Files.
    pub async fn show_downloads(&self) -> Result<()> {
        let folder = self.0.path().document_dir()?;
        let link = format!("shareddocuments://{}", folder.display());
        if let Err(error) = self.0.opener().open_url(link, None::<&str>) {
            tracing::warn!("cannot open the app Files: {error}");
        }
        Ok(())
    }

    /// Keeps the screen on, because iOS stops apps when the screen is off.
    pub fn set_transferring(&self, active: bool, _title: &str) -> Result<()> {
        Ok(self.0.run_on_main_thread(move || {
            if let Some(main_thread) = MainThreadMarker::new() {
                UIApplication::sharedApplication(main_thread).setIdleTimerDisabled(active);
            }
        })?)
    }
}

/// Another app opened files with this one.
pub fn opened(app: &AppHandle, urls: Vec<Url>) {
    for url in &urls {
        allow_access(url);
    }
    let files = to_paths(urls.into_iter());
    opened::add(
        app,
        Opened {
            files,
            ..Opened::default()
        },
    );
}

fn to_paths(urls: impl Iterator<Item = Url>) -> Vec<PathBuf> {
    urls.filter_map(|url| url.to_file_path().ok()).collect()
}

/// iOS only lends files of other apps. The app keeps the access until it ends, because the user can
/// send a file more than once.
fn allow_access(url: &Url) {
    let url: Option<Retained<NSURL>> = NSURL::URLWithString(&NSString::from_str(url.as_str()));
    if let Some(url) = url {
        // SAFETY: The only rule is to end the access later, which happens when the app ends.
        let allowed = unsafe { url.startAccessingSecurityScopedResource() };
        tracing::debug!("access to an opened file: {allowed}");
    }
}
