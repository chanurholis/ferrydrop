//! Keeps the list of nearby devices up to date.

use std::{
    collections::{HashMap, HashSet},
    net::Ipv4Addr,
    sync::Arc,
    time::Duration,
};

use ferrydrop_core::Device;
use localsend::{
    discovery::{
        DEFAULT_DISCOVERY_TIMEOUT, DeviceIdentity, DiscoveryConfig, DiscoveryEvent,
        DiscoveryHandle, HttpChannel, StatefulDevice,
    },
    model::discovery::ProtocolType,
    multicast::{
        DEFAULT_MULTICAST_GROUP, DEFAULT_MULTICAST_GROUP_V6, DEFAULT_PORT, MulticastDevice,
    },
    util::interface::{InterfaceFilter, local_interface_addresses},
};
use parking_lot::Mutex;
use tokio::sync::{RwLock, mpsc, oneshot};

use crate::convert::{secure_channel, to_device};

/// How long to wait for an answer to multicast before scanning the network.
const SCAN_DELAY: Duration = Duration::from_secs(1);

/// How long to wait for the old sockets to close when the network changes.
const STOP_TIMEOUT: Duration = Duration::from_secs(1);

/// A phone that saves power can miss one check, so a device is removed after two.
const MAX_MISSED_CHECKS: u8 = 2;

pub(crate) struct Discovery {
    device: MulticastDevice,
    identity: DeviceIdentity,
    events: mpsc::Sender<DiscoveryEvent>,
    running: RwLock<Option<Running>>,
    missed_checks: Mutex<HashMap<String, u8>>,
}

struct Running {
    handle: Arc<DiscoveryHandle>,
    stop: oneshot::Sender<()>,
    interfaces: Vec<Ipv4Addr>,
}

impl Discovery {
    pub(crate) fn new(
        device: MulticastDevice,
        identity: DeviceIdentity,
        events: mpsc::Sender<DiscoveryEvent>,
    ) -> Self {
        Self {
            device,
            identity,
            events,
            running: RwLock::new(None),
            missed_checks: Mutex::new(HashMap::new()),
        }
    }

    /// Starts discovery, or starts it again if the network of this computer changed.
    ///
    /// Returns whether it was started, which means that a new search is useful.
    pub(crate) async fn follow_network(&self) -> bool {
        let interfaces = interfaces();
        let unchanged = self
            .running
            .read()
            .await
            .as_ref()
            .is_some_and(|running| running.interfaces == interfaces);
        if unchanged {
            return false;
        }

        let mut running = self.running.write().await;
        if let Some(old) = running.take() {
            stop(old).await;
        }
        let (stop, stopped) = oneshot::channel();
        let config = DiscoveryConfig {
            group: DEFAULT_MULTICAST_GROUP,
            group_v6: Some(DEFAULT_MULTICAST_GROUP_V6),
            port: DEFAULT_PORT,
            interface_filter: InterfaceFilter::default(),
            device: self.device.clone(),
            identity: self.identity.clone(),
            timeout: DEFAULT_DISCOVERY_TIMEOUT,
            event_tx: Some(self.events.clone()),
        };
        let handle = localsend::discovery::start(config, stopped).await;
        if let Some(error) = handle.multicast_error() {
            tracing::warn!(
                "multicast is not available, so devices are found by scanning: {error:#}"
            );
        }
        *running = Some(Running {
            handle: Arc::new(handle),
            stop,
            interfaces,
        });
        true
    }

    pub(crate) async fn stop(&self) {
        if let Some(running) = self.running.write().await.take() {
            stop(running).await;
        }
    }

    pub(crate) async fn handle(&self) -> Option<Arc<DiscoveryHandle>> {
        let running = self.running.read().await;
        running.as_ref().map(|running| Arc::clone(&running.handle))
    }

    /// Tells other devices about this one.
    pub(crate) async fn announce(&self) {
        if let Some(handle) = self.handle().await {
            handle.announce().await;
        }
    }

    /// Looks for devices with multicast, and scans the network if nothing answers.
    pub(crate) async fn search(&self) {
        let Some(handle) = self.handle().await else {
            return;
        };
        let known = channels(&handle.devices());
        let result = handle
            .discover_staged(
                known,
                interfaces(),
                DEFAULT_PORT,
                ProtocolType::Https,
                SCAN_DELAY,
            )
            .await;
        if let Err(error) = result {
            tracing::warn!("searching for devices failed: {error}");
        }
    }

    /// Asks every known device whether it is still there.
    pub(crate) async fn check_devices(&self) {
        let Some(handle) = self.handle().await else {
            return;
        };
        let known = handle.devices();
        let answered: HashSet<String> =
            match handle.discover_known_http_channels(channels(&known)).await {
                Ok(devices) => devices
                    .into_iter()
                    .map(|found| found.device.fingerprint)
                    .collect(),
                Err(error) => {
                    tracing::warn!("checking devices failed: {error}");
                    return;
                }
            };

        let mut missed = self.missed_checks.lock();
        for device in known {
            let id = device.device.fingerprint;
            if answered.contains(&id) {
                missed.remove(&id);
            } else {
                let count = missed.entry(id).or_default();
                *count = count.saturating_add(1);
            }
        }
    }

    /// Notes that a device was just seen.
    pub(crate) fn seen(&self, id: &str) {
        self.missed_checks.lock().remove(id);
    }

    /// The devices that can be reached now.
    pub(crate) async fn devices(&self) -> Vec<Device> {
        let Some(handle) = self.handle().await else {
            return Vec::new();
        };
        let missed = self.missed_checks.lock();
        handle
            .devices()
            .iter()
            .filter(|device| {
                missed
                    .get(&device.device.fingerprint)
                    .is_none_or(|count| *count < MAX_MISSED_CHECKS)
            })
            .filter_map(to_device)
            .collect()
    }
}

async fn stop(running: Running) {
    // The receiver is gone if discovery stopped by itself.
    let _ = running.stop.send(());
    if tokio::time::timeout(STOP_TIMEOUT, running.handle.wait_stopped())
        .await
        .is_err()
    {
        tracing::warn!("discovery did not stop in time");
    }
}

fn channels(devices: &[StatefulDevice]) -> Vec<HttpChannel> {
    devices.iter().filter_map(secure_channel).cloned().collect()
}

fn interfaces() -> Vec<Ipv4Addr> {
    let mut addresses =
        local_interface_addresses(&InterfaceFilter::default()).unwrap_or_else(|error| {
            tracing::warn!("cannot read the network addresses of this device: {error}");
            Vec::new()
        });
    addresses.sort_unstable();
    addresses
}
