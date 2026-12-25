//! What the window can ask for.

use std::path::PathBuf;

use ferrydrop_core::{Device, Problem, ProblemKind, Settings, TrustedDevice, settings};
use ferrydrop_localsend::Content;
use ferrydrop_web::Link;
use serde::{Serialize, Serializer};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;

#[cfg(desktop)]
use crate::desktop;
#[cfg(mobile)]
use crate::phone::Phone;
use crate::{
    forward,
    opened::{Inbox, Opened},
    service::{Overview, Service, ServiceError, SystemSettings},
};

type Result<T> = std::result::Result<T, CommandError>;

/// Why a command did not work. The window gets it as a [`Problem`].
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error("{0}")]
    Service(#[from] ServiceError),
    #[error("cannot find a folder for the settings: {0}")]
    NoConfigDir(tauri::Error),
    #[error("only web links can be opened")]
    NotAWebLink,
    #[cfg(mobile)]
    #[error("{0}")]
    Phone(#[from] crate::phone::PhoneError),
    #[cfg(mobile)]
    #[error("allow access to nearby devices for FerryDrop in the settings of your phone")]
    NoNetworkPermission,
    #[error("cannot open it: {0}")]
    Open(#[from] tauri_plugin_opener::Error),
    #[cfg(target_os = "macos")]
    #[error("cannot open the share sheet: {0}")]
    ShareSheet(tauri::Error),
    #[cfg(not(target_os = "macos"))]
    #[error("this system has no share sheet")]
    NoShareSheet,
}

impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        Problem::from(self).serialize(serializer)
    }
}

impl From<&CommandError> for Problem {
    fn from(error: &CommandError) -> Self {
        match error {
            CommandError::Service(error) => error.into(),
            CommandError::NotAWebLink => Self::new(ProblemKind::NotAWebLink, "", error),
            #[cfg(mobile)]
            CommandError::NoNetworkPermission => {
                Self::new(ProblemKind::NoNetworkPermission, "", error)
            }
            CommandError::Open(reason) => Self::new(ProblemKind::CannotOpen, reason, error),
            error => Self::other(error),
        }
    }
}

/// Goes online. The window calls this when it is ready for events.
#[tauri::command]
pub async fn load(
    app: AppHandle,
    language: String,
    service: State<'_, Service>,
) -> Result<Overview> {
    let config_dir = match settings::default_config_dir() {
        Some(dir) => dir,
        None => app
            .path()
            .app_config_dir()
            .map_err(CommandError::NoConfigDir)?,
    };
    let system = SystemSettings {
        language,
        ..system_settings(&app).await?
    };
    let events = app.clone();
    let overview = service
        .start(&config_dir, system, move |event| forward(&events, &event))
        .await?;
    #[cfg(desktop)]
    desktop::translate_tray(&app);
    Ok(overview)
}

/// The user chooses everything on a computer.
#[cfg(desktop)]
async fn system_settings(_app: &AppHandle) -> Result<SystemSettings> {
    Ok(SystemSettings::default())
}

/// Asks the user for permissions, and starts to listen for shared files.
#[cfg(mobile)]
async fn system_settings(app: &AppHandle) -> Result<SystemSettings> {
    let phone = app.state::<Phone>();
    let details = phone.prepare().await?;
    if !details.may_use_network {
        return Err(CommandError::NoNetworkPermission);
    }
    phone.watch().await?;
    Ok(SystemSettings {
        device_name: Some(details.device_name),
        download_dir: Some(details.download_dir),
        ..SystemSettings::default()
    })
}

/// Looks for devices again.
#[tauri::command]
pub async fn search(service: State<'_, Service>) -> Result<()> {
    service.online().await?.node()?.search().await;
    Ok(())
}

/// Adds a device by its IP address.
#[tauri::command]
pub async fn add_device(address: String, service: State<'_, Service>) -> Result<Device> {
    let online = service.online().await?;
    let device = online.node()?.add_device(address.trim()).await;
    Ok(device.map_err(ServiceError::from)?)
}

/// Lets the user choose files. The list is empty if the user closes the dialog.
#[tauri::command]
pub async fn pick_files(window: WebviewWindow) -> Result<Vec<PathBuf>> {
    let (sender, receiver) = oneshot::channel();
    window.dialog().file().pick_files(move |files| {
        // The window is gone if this fails.
        let _ = sender.send(files);
    });
    let files = receiver.await.ok().flatten().unwrap_or_default();

    #[cfg(desktop)]
    return Ok(files.into_iter().filter_map(to_path).collect());
    #[cfg(mobile)]
    {
        let files = files.iter().map(ToString::to_string).collect();
        Ok(window.state::<Phone>().copy_files(files).await?)
    }
}

/// Phones cannot send folders.
#[cfg(mobile)]
#[tauri::command]
pub async fn pick_folder() -> Option<PathBuf> {
    None
}

/// Lets the user choose a folder.
#[cfg(desktop)]
#[tauri::command]
pub async fn pick_folder(window: WebviewWindow) -> Option<PathBuf> {
    let (sender, receiver) = oneshot::channel();
    window.dialog().file().pick_folder(move |folder| {
        // The window is gone if this fails.
        let _ = sender.send(folder);
    });
    receiver.await.ok().flatten().and_then(to_path)
}

#[cfg(desktop)]
fn to_path(file: tauri_plugin_dialog::FilePath) -> Option<PathBuf> {
    file.into_path()
        .inspect_err(|error| tracing::warn!("a chosen file has no path: {error}"))
        .ok()
}

/// Sends files and returns the id of the transfer.
#[tauri::command]
pub async fn send_files(
    device_id: String,
    paths: Vec<PathBuf>,
    pin: Option<String>,
    service: State<'_, Service>,
) -> Result<String> {
    send(&service, &device_id, Content::Files(paths), pin).await
}

/// Sends a text or a link and returns the id of the transfer.
#[tauri::command]
pub async fn send_text(
    device_id: String,
    text: String,
    pin: Option<String>,
    service: State<'_, Service>,
) -> Result<String> {
    send(&service, &device_id, Content::Text(text), pin).await
}

async fn send(
    service: &Service,
    device_id: &str,
    content: Content,
    pin: Option<String>,
) -> Result<String> {
    let online = service.online().await?;
    let id = online.node()?.send(device_id, content, pin).await;
    Ok(id.map_err(ServiceError::from)?)
}

/// Accepts or refuses an offer. Returns `false` if the sender did not wait.
#[tauri::command]
pub async fn answer(
    app: AppHandle,
    offer_id: String,
    accept: bool,
    service: State<'_, Service>,
) -> Result<bool> {
    #[cfg(desktop)]
    crate::notifications::dismiss(&app, &offer_id, "FerryDrop");
    #[cfg(mobile)]
    let _ = app;
    Ok(service.online().await?.node()?.answer(&offer_id, accept))
}

/// Accepts files from a device without a question from now on. Returns all trusted devices.
#[tauri::command]
pub async fn trust_device(
    device: TrustedDevice,
    service: State<'_, Service>,
) -> Result<Vec<TrustedDevice>> {
    let online = service.online().await?;
    online.trusted.add(device).map_err(ServiceError::from)?;
    Ok(online.trusted.devices())
}

/// Asks again before files from this device are saved. Returns all trusted devices.
#[tauri::command]
pub async fn distrust_device(
    id: String,
    service: State<'_, Service>,
) -> Result<Vec<TrustedDevice>> {
    let online = service.online().await?;
    online.trusted.remove(&id).map_err(ServiceError::from)?;
    Ok(online.trusted.devices())
}

/// Stops a transfer. Returns `false` if it already ended.
#[tauri::command]
pub async fn cancel(transfer_id: String, service: State<'_, Service>) -> Result<bool> {
    Ok(service.online().await?.node()?.cancel(&transfer_id).await)
}

/// Opens a page for devices that only have a browser, and returns the links to it.
#[tauri::command]
pub async fn start_sharing(
    paths: Vec<PathBuf>,
    pin: Option<String>,
    service: State<'_, Service>,
) -> Result<Vec<Link>> {
    Ok(service.start_sharing(paths, pin).await?)
}

/// Closes the page for browsers.
#[tauri::command]
pub async fn stop_sharing(service: State<'_, Service>) -> Result<()> {
    service.stop_sharing().await;
    Ok(())
}

/// Opens the share sheet of the system, which includes the real AirDrop.
#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn open_share_sheet(
    window: WebviewWindow,
    paths: Vec<PathBuf>,
    text: Option<String>,
) -> Result<()> {
    use crate::share_sheet::{self, Content};

    let content = match text.as_deref().map(str::trim) {
        Some(link) if is_web_link(link) => Content::Link(link.to_owned()),
        Some(text) => Content::Text(text.to_owned()),
        None => Content::Files(paths),
    };
    share_sheet::open(&window, content).map_err(CommandError::ShareSheet)
}

/// The window has no button for this on other systems.
#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub async fn open_share_sheet() -> Result<()> {
    Err(CommandError::NoShareSheet)
}

/// Saves the settings and uses them right away.
#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    settings: Settings,
    service: State<'_, Service>,
) -> Result<Overview> {
    let overview = service.change_settings(settings).await?;
    #[cfg(desktop)]
    desktop::translate_tray(&app);
    #[cfg(mobile)]
    let _ = app;
    Ok(overview)
}

/// Shows the folder with received files.
#[cfg(mobile)]
#[tauri::command]
pub async fn show_file(app: AppHandle) -> Result<()> {
    Ok(app.state::<Phone>().show_downloads().await?)
}

/// Shows a received file in the file manager. The file is never opened.
#[cfg(desktop)]
#[tauri::command]
pub async fn show_file(path: PathBuf) -> Result<()> {
    Ok(tauri_plugin_opener::reveal_item_in_dir(path)?)
}

/// Opens a link in the browser of the user.
#[tauri::command]
pub async fn open_link(app: AppHandle, url: String) -> Result<()> {
    if !is_web_link(&url) {
        return Err(CommandError::NotAWebLink);
    }
    Ok(app.opener().open_url(url, None::<&str>)?)
}

/// Returns everything that other apps opened with this one, and forgets it.
#[tauri::command]
pub async fn take_opened(inbox: State<'_, Inbox>) -> Result<Opened> {
    Ok(inbox.take())
}

/// The window does not need these files any more.
#[tauri::command]
pub async fn forget_files(app: AppHandle, paths: Vec<PathBuf>) {
    #[cfg(mobile)]
    crate::phone::delete_copies(&app, &paths);
    #[cfg(desktop)]
    let _ = (app, paths);
}

/// Other kinds of links can start programs, so they are refused.
fn is_web_link(url: &str) -> bool {
    let is_web = url.starts_with("https://") || url.starts_with("http://");
    is_web && !url.contains(|character: char| character.is_whitespace() || character.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_can_be_opened() {
        assert!(is_web_link("https://example.com/?q=1#top"));
        assert!(is_web_link("http://192.168.1.20:8080"));
        assert!(!is_web_link("file:///etc/passwd"));
        assert!(!is_web_link("javascript:alert(1)"));
        assert!(!is_web_link("https://example.com --option"));
        assert!(!is_web_link("example.com"));
    }
}
