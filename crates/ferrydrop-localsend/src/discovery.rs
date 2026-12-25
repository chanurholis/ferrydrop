//! Keeps the list of nearby devices up to date.

use std::{
    collections::{HashMap, HashSet},
    net::Ipv4Addr,
    sync::Arc,
    time::{Duration, SystemTime},
};

use ferrydrop_core::Device;
use localsend::{
    discovery::{
        DEFAULT_DISCOVERY_TIMEOUT, DeviceIdentity, DiscoveryConfig, DiscoveryEvent,
        DiscoveryHandle, HttpChannel, Outbound, StatefulDevice,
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
    missed_checks: Mutex<HashMap<String, MissedChecks>>,
}

/// The checks that a device did not answer.
struct MissedChecks {
    count: u8,
    /// When the first of these checks started.
    since: SystemTime,
}

impl MissedChecks {
    /// Whether the device is gone. A device that was seen after the first missed check is not.
    fn is_gone(&self, last_seen: Option<SystemTime>) -> bool {
        self.count >= MAX_MISSED_CHECKS && !self.is_outdated(last_seen)
    }

    fn is_outdated(&self, last_seen: Option<SystemTime>) -> bool {
        last_seen.is_some_and(|last_seen| last_seen > self.since)
    }

    /// Adds a check that started at `started`.
    fn add(&mut self, started: SystemTime, last_seen: Option<SystemTime>) {
        if self.is_outdated(last_seen) {
            *self = Self {
                count: 0,
                since: started,
            };
        }
        self.count = self.count.saturating_add(1);
    }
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

    pub(crate) fn is_this_device(&self, id: &str) -> bool {
        self.device.fingerprint == id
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
        let started = SystemTime::now();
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
        for device in handle.devices() {
            let id = &device.device.fingerprint;
            if answered.contains(id) {
                missed.remove(id);
            } else if known.iter().any(|known| known.device.fingerprint == *id) {
                missed
                    .entry(id.clone())
                    .or_insert(MissedChecks {
                        count: 0,
                        since: started,
                    })
                    .add(started, last_seen(&device));
            }
        }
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
                    .is_none_or(|checks| !checks.is_gone(last_seen(device)))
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

/// When this device and the other one last exchanged a request.
fn last_seen(device: &StatefulDevice) -> Option<SystemTime> {
    device
        .channels
        .values()
        .flat_map(|state| {
            let answered = match state.outbound {
                Outbound::Reachable(time) => Some(time),
                Outbound::Untested | Outbound::Failed(_) => None,
            };
            [answered, state.inbound]
        })
        .flatten()
        .max()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn a_device_is_gone_after_two_missed_checks() {
        let mut checks = MissedChecks {
            count: 0,
            since: at(10),
        };

        checks.add(at(10), Some(at(5)));
        assert!(!checks.is_gone(Some(at(5))));

        checks.add(at(20), Some(at(5)));
        assert!(checks.is_gone(Some(at(5))));
    }

    #[test]
    fn a_device_returns_when_it_is_seen_again() {
        let mut checks = MissedChecks {
            count: 2,
            since: at(10),
        };
        assert!(!checks.is_gone(Some(at(15))));

        checks.add(at(20), Some(at(15)));
        assert!(!checks.is_gone(Some(at(15))));

        checks.add(at(30), Some(at(15)));
        assert!(checks.is_gone(Some(at(15))));
    }
}
