//! Keeps this device online while the app is running.

use std::path::{Path, PathBuf};

use ferrydrop_core::{
    Device, DeviceKind, Event, FileStore, Identity, Settings, identity::IdentityError,
    settings::SettingsError, text::clean_name,
};
use ferrydrop_localsend::{Node, NodeConfig, NodeError};
use ferrydrop_web::{Link, Sharing, SharingConfig, SharingError};
use serde::Serialize;
use tokio::sync::{Mutex, RwLock, RwLockReadGuard, mpsc};

/// Lower ports are reserved for system services.
const FIRST_FREE_PORT: u16 = 1024;

/// The port of the page for browsers. A fixed port is easier to allow in a firewall.
const BROWSER_PORT: u16 = 53318;

/// Why something did not work. The text is shown to the user.
#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("the app is not ready yet")]
    NotReady,
    #[error("the device needs a name")]
    NameMissing,
    #[error("the port must be between {FIRST_FREE_PORT} and {}", u16::MAX)]
    InvalidPort,
    #[error("{} is not a folder", .0.display())]
    NotAFolder(PathBuf),
    #[error("{0}")]
    Identity(#[from] IdentityError),
    #[error("{0}")]
    Settings(#[from] SettingsError),
    #[error("{0}")]
    Node(#[from] NodeError),
    #[error("{0}")]
    Sharing(#[from] SharingError),
}

/// What the window needs to know when it opens.
#[derive(Clone, Debug, Serialize)]
pub struct Overview {
    settings: Settings,
    /// The port in use. It differs from the settings if another program uses that port.
    port: u16,
    /// The devices that were found so far.
    devices: Vec<Device>,
}

/// This device, online or not.
#[derive(Default)]
pub struct Service {
    online: RwLock<Option<Online>>,
    sharing: Mutex<Option<Sharing>>,
}

/// The parts that exist while this device is online.
pub struct Online {
    pub node: Node,
    pub settings: Settings,
    config_dir: PathBuf,
    identity: Identity,
    events: mpsc::UnboundedSender<Event>,
}

impl Service {
    /// Goes online, unless that already happened. Everything that happens is given to `on_event`.
    pub async fn start(
        &self,
        config_dir: &Path,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Result<Overview, ServiceError> {
        let mut online = self.online.write().await;
        if let Some(online) = &*online {
            return Ok(online.overview());
        }

        let settings = Settings::load(config_dir)?;
        let identity = Identity::load_or_create(config_dir)?;
        let (events, mut receiver) = mpsc::unbounded_channel();
        let node = start_node(&settings, &identity, &events).await?;
        tokio::spawn(async move {
            while let Some(event) = receiver.recv().await {
                on_event(event);
            }
        });

        let started = online.insert(Online {
            node,
            settings,
            config_dir: config_dir.to_owned(),
            identity,
            events,
        });
        Ok(started.overview())
    }

    /// The parts of this device, as long as it is online.
    pub async fn online(&self) -> Result<RwLockReadGuard<'_, Online>, ServiceError> {
        RwLockReadGuard::try_map(self.online.read().await, Option::as_ref)
            .map_err(|_| ServiceError::NotReady)
    }

    /// Opens a page for devices that only have a browser. It replaces the previous page.
    pub async fn start_sharing(
        &self,
        files: Vec<PathBuf>,
        pin: Option<String>,
    ) -> Result<Vec<Link>, ServiceError> {
        let online = self.online().await?;
        let mut sharing = self.sharing.lock().await;
        if let Some(previous) = sharing.take() {
            previous.stop().await;
        }

        let config = SharingConfig {
            name: online.settings.device_name.clone(),
            files,
            store: FileStore::new(&online.settings.download_dir),
            pin,
            port: BROWSER_PORT,
        };
        let started = Sharing::start(config, online.events.clone()).await?;
        Ok(sharing.insert(started).links().to_vec())
    }

    /// Closes the page for browsers.
    pub async fn stop_sharing(&self) {
        if let Some(sharing) = self.sharing.lock().await.take() {
            sharing.stop().await;
        }
    }

    /// Whether the app stays online when its window is closed.
    pub async fn keeps_running(&self) -> bool {
        let online = self.online.read().await;
        online
            .as_ref()
            .is_some_and(|online| online.settings.keep_running)
    }

    /// Cancels everything and goes offline.
    pub async fn stop(&self) {
        self.stop_sharing().await;
        if let Some(online) = self.online.write().await.take() {
            online.node.stop().await;
        }
    }

    /// Saves the settings and goes online again with them.
    pub async fn change_settings(&self, settings: Settings) -> Result<Overview, ServiceError> {
        let settings = check(settings)?;
        let mut guard = self.online.write().await;
        let previous = guard.take().ok_or(ServiceError::NotReady)?;
        if let Err(error) = settings.save(&previous.config_dir) {
            *guard = Some(previous);
            return Err(error.into());
        }

        // The old port must be free before it can be used again. If going online fails, the window
        // can call `start` to try again.
        previous.node.stop().await;
        let node = start_node(&settings, &previous.identity, &previous.events).await?;
        let online = guard.insert(Online {
            node,
            settings,
            config_dir: previous.config_dir,
            identity: previous.identity,
            events: previous.events,
        });
        Ok(online.overview())
    }
}

impl Online {
    fn overview(&self) -> Overview {
        Overview {
            settings: self.settings.clone(),
            port: self.node.port(),
            devices: self.node.devices(),
        }
    }
}

async fn start_node(
    settings: &Settings,
    identity: &Identity,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<Node, NodeError> {
    let config = NodeConfig {
        identity: identity.clone(),
        name: settings.device_name.clone(),
        kind: device_kind(),
        port: settings.port,
        store: FileStore::new(&settings.download_dir),
    };
    Node::start(config, events.clone()).await
}

fn device_kind() -> DeviceKind {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        DeviceKind::Phone
    } else {
        DeviceKind::Computer
    }
}

fn check(mut settings: Settings) -> Result<Settings, ServiceError> {
    if settings.device_name.trim().is_empty() {
        return Err(ServiceError::NameMissing);
    }
    settings.device_name = clean_name(&settings.device_name);
    if settings.port < FIRST_FREE_PORT {
        return Err(ServiceError::InvalidPort);
    }
    if !settings.download_dir.is_dir() {
        return Err(ServiceError::NotAFolder(settings.download_dir));
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saves settings that use a free port, so that tests can run at the same time.
    fn prepare(dir: &Path) -> Settings {
        let settings = Settings {
            device_name: "Desk".to_owned(),
            download_dir: dir.to_owned(),
            port: 0,
            ..Settings::default()
        };
        settings.save(dir).unwrap();
        settings
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn starts_only_once() {
        let dir = tempfile::tempdir().unwrap();
        prepare(dir.path());
        let service = Service::default();
        assert!(matches!(
            service.online().await,
            Err(ServiceError::NotReady)
        ));

        let first = service.start(dir.path(), |_| {}).await.unwrap();
        let second = service.start(dir.path(), |_| {}).await.unwrap();

        assert_eq!(first.port, second.port);
        assert_eq!(service.online().await.unwrap().node.port(), first.port);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn uses_and_keeps_new_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = prepare(dir.path());
        let service = Service::default();
        let port = service.start(dir.path(), |_| {}).await.unwrap().port;

        settings.device_name = " Kitchen ".to_owned();
        settings.port = port;
        let overview = service.change_settings(settings).await.unwrap();

        assert_eq!(overview.settings.device_name, "Kitchen");
        assert_eq!(overview.port, port);
        assert_eq!(Settings::load(dir.path()).unwrap(), overview.settings);
    }

    #[test]
    fn refuses_settings_that_cannot_work() {
        let dir = tempfile::tempdir().unwrap();
        let valid = Settings {
            port: 53317,
            ..prepare(dir.path())
        };
        let nameless = Settings {
            device_name: "  ".to_owned(),
            ..valid.clone()
        };
        let reserved = Settings {
            port: 80,
            ..valid.clone()
        };
        let missing = Settings {
            download_dir: dir.path().join("missing"),
            ..valid.clone()
        };

        assert!(check(valid).is_ok());
        assert!(matches!(check(nameless), Err(ServiceError::NameMissing)));
        assert!(matches!(check(reserved), Err(ServiceError::InvalidPort)));
        assert!(matches!(check(missing), Err(ServiceError::NotAFolder(_))));
    }
}
