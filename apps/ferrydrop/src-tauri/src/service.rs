//! Keeps this device online while the app is running.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use ferrydrop_core::{
    ConfigFileError, Device, DeviceKind, Event, FileStore, Identity, Problem, ProblemKind,
    Settings, TrustStore, TrustedDevice, identity::IdentityError, text::clean_name,
};
use ferrydrop_localsend::{Node, NodeConfig, NodeError};
use ferrydrop_web::{Link, Sharing, SharingConfig, SharingError};
use serde::Serialize;
use tokio::sync::{Mutex, RwLock, RwLockReadGuard, mpsc};

use crate::texts;

/// Lower ports are reserved for system services.
const FIRST_FREE_PORT: u16 = 1024;

/// The port of the page for browsers. A fixed port is easier to allow in a firewall.
const BROWSER_PORT: u16 = 53318;

/// Why something did not work. The text is shown to the user.
#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("the app is not ready yet")]
    NotReady,
    #[error("this device is hidden; make it visible first")]
    Hidden,
    #[error("the device needs a name")]
    NameMissing,
    #[error("the port must be between {FIRST_FREE_PORT} and {}", u16::MAX)]
    InvalidPort,
    #[error("{} is not a folder", .0.display())]
    NotAFolder(PathBuf),
    #[error("{0}")]
    Identity(#[from] IdentityError),
    #[error("{0}")]
    Settings(#[from] ConfigFileError),
    #[error("{0}")]
    Node(#[from] NodeError),
    #[error("{0}")]
    Sharing(#[from] SharingError),
}

impl From<&ServiceError> for Problem {
    fn from(error: &ServiceError) -> Self {
        let (kind, detail) = match error {
            ServiceError::NotReady => (ProblemKind::NotReady, String::new()),
            ServiceError::Hidden => (ProblemKind::Hidden, String::new()),
            ServiceError::NameMissing => (ProblemKind::NameMissing, String::new()),
            ServiceError::InvalidPort => (
                ProblemKind::InvalidPort,
                format!("{FIRST_FREE_PORT}–{}", u16::MAX),
            ),
            ServiceError::NotAFolder(path) => (ProblemKind::NotAFolder, path.display().to_string()),
            ServiceError::Identity(error) => return error.into(),
            ServiceError::Settings(error) => return error.into(),
            ServiceError::Node(error) => return error.into(),
            ServiceError::Sharing(error) => return error.into(),
        };
        Self::new(kind, detail, error)
    }
}

/// What the window needs to know when it opens.
#[derive(Clone, Debug, Serialize)]
pub struct Overview {
    settings: Settings,
    /// The port in use. It differs from the settings if another program uses that port. A hidden
    /// device uses no port.
    port: Option<u16>,
    /// The devices that were found so far.
    devices: Vec<Device>,
    /// The devices that may send files without a question.
    trusted: Vec<TrustedDevice>,
    /// Whether this system has a share sheet with AirDrop.
    has_share_sheet: bool,
    /// Phones have fewer choices, for example no folders.
    is_phone: bool,
    /// The language in use, such as "en".
    language: &'static str,
}

/// Values that the system chooses instead of the user, if it does.
#[derive(Debug, Default)]
pub struct SystemSettings {
    /// The name that is used until the user chooses another one.
    pub device_name: Option<String>,
    /// The only folder where files can be saved.
    pub download_dir: Option<PathBuf>,
    /// The language of the system, such as "id-ID".
    pub language: String,
}

/// This device, online or not.
#[derive(Default)]
pub struct Service {
    online: RwLock<Option<Online>>,
    sharing: Mutex<Option<Sharing>>,
}

/// The parts that exist while the app is running.
pub struct Online {
    /// This device on the network, or `None` while it is hidden.
    node: Option<Node>,
    pub settings: Settings,
    pub trusted: Arc<TrustStore>,
    config_dir: PathBuf,
    system_language: String,
    identity: Identity,
    events: mpsc::UnboundedSender<Event>,
}

impl Service {
    /// Goes online, unless that already happened. Everything that happens is given to `on_event`.
    pub async fn start(
        &self,
        config_dir: &Path,
        system: SystemSettings,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Result<Overview, ServiceError> {
        let mut online = self.online.write().await;
        if let Some(online) = &*online {
            return Ok(online.overview());
        }

        let system_language = system.language.clone();
        let settings = system.apply(Settings::load(config_dir)?);
        texts::use_language(settings.language, &system_language);
        let identity = Identity::load_or_create(config_dir)?;
        let (events, mut receiver) = mpsc::unbounded_channel();
        let trusted = Arc::new(TrustStore::load(config_dir)?);
        let node = start_node(&settings, &identity, &trusted, &events).await?;
        tokio::spawn(async move {
            while let Some(event) = receiver.recv().await {
                on_event(event);
            }
        });

        let started = online.insert(Online {
            node,
            settings,
            trusted,
            config_dir: config_dir.to_owned(),
            system_language,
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
        let online = self.online.write().await.take();
        if let Some(node) = online.and_then(|online| online.node) {
            node.stop().await;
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
        texts::use_language(settings.language, &previous.system_language);

        // The old port must be free before it can be used again. If going online fails, the window
        // can call `start` to try again.
        if let Some(node) = previous.node {
            node.stop().await;
        }
        let node = start_node(
            &settings,
            &previous.identity,
            &previous.trusted,
            &previous.events,
        )
        .await?;
        let online = guard.insert(Online {
            node,
            settings,
            trusted: previous.trusted,
            config_dir: previous.config_dir,
            system_language: previous.system_language,
            identity: previous.identity,
            events: previous.events,
        });
        Ok(online.overview())
    }
}

impl SystemSettings {
    fn apply(self, mut settings: Settings) -> Settings {
        if settings.device_name == Settings::default().device_name
            && let Some(name) = self.device_name
        {
            settings.device_name = name;
        }
        if let Some(download_dir) = self.download_dir {
            settings.download_dir = download_dir;
        }
        settings
    }
}

impl Online {
    /// This device on the network.
    pub fn node(&self) -> Result<&Node, ServiceError> {
        self.node.as_ref().ok_or(ServiceError::Hidden)
    }

    fn overview(&self) -> Overview {
        Overview {
            settings: self.settings.clone(),
            port: self.node.as_ref().map(Node::port),
            devices: self.node.as_ref().map(Node::devices).unwrap_or_default(),
            trusted: self.trusted.devices(),
            has_share_sheet: cfg!(target_os = "macos"),
            is_phone: cfg!(mobile),
            language: texts::in_use().code(),
        }
    }
}

/// Goes online, unless the user wants to be hidden. Looking for other devices tells them about this
/// one, so a hidden device cannot do that either.
async fn start_node(
    settings: &Settings,
    identity: &Identity,
    trusted: &Arc<TrustStore>,
    events: &mpsc::UnboundedSender<Event>,
) -> Result<Option<Node>, NodeError> {
    if !settings.visible {
        return Ok(None);
    }
    let config = NodeConfig {
        identity: identity.clone(),
        name: settings.device_name.clone(),
        kind: device_kind(),
        port: settings.port,
        store: FileStore::new(&settings.download_dir),
        trusted: Arc::clone(trusted),
    };
    Node::start(config, events.clone()).await.map(Some)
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

        let first = service
            .start(dir.path(), SystemSettings::default(), |_| {})
            .await
            .unwrap();
        let second = service
            .start(dir.path(), SystemSettings::default(), |_| {})
            .await
            .unwrap();

        assert_eq!(first.port, second.port);
        assert!(first.port.is_some());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn uses_and_keeps_new_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = prepare(dir.path());
        let service = Service::default();
        let port = service
            .start(dir.path(), SystemSettings::default(), |_| {})
            .await
            .unwrap()
            .port;

        settings.device_name = " Kitchen ".to_owned();
        settings.port = port.unwrap();
        let overview = service.change_settings(settings).await.unwrap();

        assert_eq!(overview.settings.device_name, "Kitchen");
        assert_eq!(overview.port, port);
        assert_eq!(Settings::load(dir.path()).unwrap(), overview.settings);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_hidden_device_is_offline() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = prepare(dir.path());
        let service = Service::default();
        let port = service
            .start(dir.path(), SystemSettings::default(), |_| {})
            .await
            .unwrap()
            .port;

        settings.visible = false;
        settings.port = port.unwrap();
        let hidden = service.change_settings(settings.clone()).await.unwrap();
        let answer = std::net::TcpStream::connect(("127.0.0.1", settings.port));

        assert_eq!(hidden.port, None);
        assert!(answer.is_err());
        assert!(matches!(
            service.online().await.unwrap().node(),
            Err(ServiceError::Hidden)
        ));

        settings.visible = true;
        let visible = service.change_settings(settings).await.unwrap();
        assert_eq!(visible.port, port);
    }

    #[test]
    fn a_phone_chooses_the_name_until_the_user_does() {
        let system = || SystemSettings {
            device_name: Some("Pixel".to_owned()),
            download_dir: Some(PathBuf::from("downloads")),
            language: String::new(),
        };
        let mut settings = Settings::default();

        let applied = system().apply(settings.clone());
        assert_eq!(applied.device_name, "Pixel");
        assert_eq!(applied.download_dir, Path::new("downloads"));

        settings.device_name = "My phone".to_owned();
        assert_eq!(system().apply(settings).device_name, "My phone");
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
