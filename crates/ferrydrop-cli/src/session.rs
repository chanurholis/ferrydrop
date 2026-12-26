//! Goes online with the settings of the user.

use std::{path::PathBuf, sync::Arc};

use anyhow::Context;
use ferrydrop_core::{DeviceKind, Event, FileStore, Identity, Settings, TrustStore, settings};
use ferrydrop_localsend::{Node, NodeConfig};
use tokio::sync::mpsc;

use crate::{args::Cli, output::Notice};

/// This device on the network, and what happens there.
pub struct Session {
    /// This device.
    pub node: Node,
    /// What happens.
    pub events: mpsc::UnboundedReceiver<Event>,
    /// The name that others see.
    pub name: String,
    id: String,
}

/// The folder for settings and the device identity.
pub fn config_dir(cli: &Cli) -> anyhow::Result<PathBuf> {
    cli.config_dir
        .clone()
        .or_else(settings::default_config_dir)
        .context("this system has no home folder; use --config-dir")
}

impl Session {
    /// Goes online. Files are saved to `download_dir`, or to the folder from the settings.
    pub async fn start(cli: &Cli, download_dir: Option<PathBuf>) -> anyhow::Result<Self> {
        let dir = config_dir(cli)?;
        let settings = Settings::load(&dir)?;
        let name = cli.name.clone().unwrap_or(settings.device_name);

        let identity = Identity::load_or_create(&dir)?;
        let id = identity.fingerprint().to_owned();

        let (sender, events) = mpsc::unbounded_channel();
        let config = NodeConfig {
            identity,
            name: name.clone(),
            kind: DeviceKind::Computer,
            port: cli.port.unwrap_or(settings.port),
            store: FileStore::new(download_dir.unwrap_or(settings.download_dir)),
            trusted: Arc::new(TrustStore::load(&dir)?),
        };
        let node = Node::start(config, sender).await?;
        Ok(Self {
            node,
            events,
            name,
            id,
        })
    }

    /// What scripts need to know about this device.
    pub fn ready(&self) -> Notice<'_> {
        Notice::Ready {
            id: &self.id,
            name: &self.name,
            port: self.node.port(),
        }
    }
}
