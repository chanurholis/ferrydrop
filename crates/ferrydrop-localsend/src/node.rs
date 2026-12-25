//! This device on the network.

use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use ferrydrop_core::{
    Device, DeviceKind, Event, FileStore, Identity, Problem, ProblemKind, TrustStore,
    outgoing::UnreadableError, text::clean_name,
};
use localsend::{
    discovery::{DeviceIdentity, DiscoveryEvent},
    http::{
        dto_v2::RegisterDtoV2,
        server::{
            ServerConfigV2, ServerHandle, TlsConfig, start_with_port, v2::ServerEventV2,
            web::WebConfig,
        },
        state::ClientInfo,
    },
    model::discovery::{PROTOCOL_VERSION_V2, ProtocolType},
    multicast::{DEFAULT_PORT, MulticastDevice},
};
use parking_lot::Mutex;
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::MissedTickBehavior,
};
use tokio_util::sync::CancellationToken;

use crate::{
    convert::{from_kind, inbound_device, secure_channel, to_device},
    discovery::Discovery,
    receive::{Peer, Receiving},
    send::{Content, Package, Sending, Target},
};

/// How often to check whether devices are still there and whether the network changed.
const CHECK_INTERVAL: Duration = Duration::from_secs(10);

/// Announce this device on every sixth check, for devices that were asleep before.
const CHECKS_PER_ANNOUNCEMENT: u32 = 6;

/// How often to try to reach a device at an address that the user entered.
const MAX_ATTEMPTS: u32 = 3;

const STOP_TIMEOUT: Duration = Duration::from_secs(2);
const EVENT_CAPACITY: usize = 64;

/// How this device appears on the network.
pub struct NodeConfig {
    /// The certificate of this device.
    pub identity: Identity,
    /// The name that others see.
    pub name: String,
    /// The kind of this device.
    pub kind: DeviceKind,
    /// The port to listen on. If another program uses it, a free port is used instead.
    pub port: u16,
    /// Where received files are saved.
    pub store: FileStore,
    /// The devices that may send files without a question.
    pub trusted: Arc<TrustStore>,
}

/// Why something on the network did not work.
#[derive(Debug, thiserror::Error)]
pub enum NodeError {
    /// The server could not start.
    #[error("cannot listen on port {port}: {reason}")]
    Start {
        /// The port that was tried.
        port: u16,
        /// The reason.
        reason: String,
    },
    /// The text is not an IP address.
    #[error("{0:?} is not an IP address, such as 192.168.1.20")]
    InvalidAddress(String),
    /// Nothing answered at the address.
    #[error("no device answered at {0}")]
    NoAnswer(String),
    /// The address belongs to this device.
    #[error("{0} is this device")]
    ThisDevice(String),
    /// The device left, or was never found.
    #[error("the device is not nearby any more")]
    UnknownDevice,
    /// There are no files and no text.
    #[error("there is nothing to send")]
    NothingToSend,
    /// A file cannot be sent.
    #[error("{0}")]
    Unreadable(#[from] UnreadableError),
    /// Sending could not start.
    #[error("cannot send: {0}")]
    Send(String),
}

impl From<&NodeError> for Problem {
    fn from(error: &NodeError) -> Self {
        let (kind, detail) = match error {
            NodeError::Start { port, reason } => {
                (ProblemKind::PortUnavailable, format!("{port}: {reason}"))
            }
            NodeError::InvalidAddress(address) => (ProblemKind::InvalidAddress, address.clone()),
            NodeError::NoAnswer(address) => (ProblemKind::NoAnswer, address.clone()),
            NodeError::ThisDevice(address) => (ProblemKind::ThisDevice, address.clone()),
            NodeError::UnknownDevice => (ProblemKind::DeviceGone, String::new()),
            NodeError::NothingToSend => (ProblemKind::NothingToSend, String::new()),
            NodeError::Unreadable(error) => return error.into(),
            NodeError::Send(_) => return Self::other(error),
        };
        Self::new(kind, detail, error)
    }
}

/// This device on the network. It finds other devices and is found by them until it is stopped.
pub struct Node {
    shared: Arc<Shared>,
    server_stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

struct Shared {
    server: ServerHandle,
    discovery: Discovery,
    receiving: Receiving,
    sending: Sending,
    events: mpsc::UnboundedSender<Event>,
    devices: Mutex<Vec<Device>>,
    checking: tokio::sync::Mutex<u32>,
    shutdown: CancellationToken,
}

impl Node {
    /// Goes online. What happens is reported to `events`.
    pub async fn start(
        config: NodeConfig,
        events: mpsc::UnboundedSender<Event>,
    ) -> Result<Self, NodeError> {
        let (server_events, server_receiver) = mpsc::channel(EVENT_CAPACITY);
        let (server, server_stop) = start_server(&config, server_events).await?;
        let (discovery_events, discovery_receiver) = mpsc::channel(EVENT_CAPACITY);
        let discovery = Discovery::new(
            MulticastDevice {
                alias: config.name.clone(),
                version: PROTOCOL_VERSION_V2.to_owned(),
                device_model: Some(system_name().to_owned()),
                device_type: Some(from_kind(config.kind)),
                fingerprint: config.identity.fingerprint().to_owned(),
                port: server.port(),
                protocol: ProtocolType::Https,
                download: false,
            },
            DeviceIdentity {
                cert_pem: config.identity.certificate_pem().to_owned(),
                private_key_pem: config.identity.private_key_pem().to_owned(),
            },
            discovery_events,
        );

        let info = RegisterDtoV2 {
            alias: config.name.clone(),
            version: PROTOCOL_VERSION_V2.to_owned(),
            device_model: Some(system_name().to_owned()),
            device_type: Some(from_kind(config.kind)),
            fingerprint: config.identity.fingerprint().to_owned(),
            port: server.port(),
            protocol: ProtocolType::Https,
            download: false,
        };
        let shared = Arc::new(Shared {
            server,
            discovery,
            sending: Sending::new(config.identity.clone(), info, events.clone()),
            receiving: Receiving::new(
                config.identity,
                config.store,
                config.trusted,
                events.clone(),
            ),
            events,
            devices: Mutex::default(),
            checking: tokio::sync::Mutex::default(),
            shutdown: CancellationToken::new(),
        });
        shared.discovery.follow_network().await;
        shared.spawn_search();
        let task = tokio::spawn(run(
            Arc::clone(&shared),
            server_receiver,
            discovery_receiver,
        ));

        Ok(Self {
            shared,
            server_stop,
            task,
        })
    }

    /// The port that other devices connect to.
    pub fn port(&self) -> u16 {
        self.shared.server.port()
    }

    /// The devices that can receive files now.
    pub fn devices(&self) -> Vec<Device> {
        self.shared.devices.lock().clone()
    }

    /// Looks for devices again. New devices are reported as events.
    pub async fn search(&self) {
        self.shared.discovery.search().await;
        self.shared.publish_devices().await;
    }

    /// Adds a device by its IP address, with or without a port.
    pub async fn add_device(&self, address: &str) -> Result<Device, NodeError> {
        let (ip, port) = parse_address(address)?;
        let no_answer = || NodeError::NoAnswer(address.to_owned());

        let handle = self.shared.discovery.handle().await.ok_or_else(no_answer)?;
        let ip = ip.to_string();
        let mut attempt = 1;
        let found = loop {
            match handle.discover(&ip, port, ProtocolType::Https).await {
                Ok(found) => break found,
                // Each attempt is short, and a crowded Wi-Fi network can lose it.
                Err(error) => {
                    tracing::debug!("no answer from {address} to attempt {attempt}: {error}");
                    if attempt == MAX_ATTEMPTS {
                        return Err(no_answer());
                    }
                    attempt += 1;
                }
            }
        };
        let found = found.ok_or_else(|| NodeError::ThisDevice(address.to_owned()))?;
        self.shared.publish_devices().await;
        to_device(&found).ok_or_else(no_answer)
    }

    /// Sends files, a text or a link. Returns the id of the transfer. The result is reported as
    /// events.
    pub async fn send(
        &self,
        device_id: &str,
        content: Content,
        pin: Option<String>,
    ) -> Result<String, NodeError> {
        // Reading many files can take a while.
        let package = tokio::task::spawn_blocking(|| Package::new(content))
            .await
            .map_err(|error| NodeError::Send(error.to_string()))??;

        let handle = self.shared.discovery.handle().await;
        let device = handle
            .and_then(|handle| handle.device_by_fingerprint(device_id))
            .ok_or(NodeError::UnknownDevice)?;
        let channel = secure_channel(&device).ok_or(NodeError::UnknownDevice)?;
        let target = Target {
            name: clean_name(&device.device.alias),
            fingerprint: device.device.fingerprint.clone(),
            channel: channel.clone(),
        };
        self.shared.sending.start(target, package, pin)
    }

    /// Accepts or refuses an offer. Returns `false` if the offer is no longer valid.
    pub fn answer(&self, offer_id: &str, accept: bool) -> bool {
        self.shared.receiving.answer(offer_id, accept)
    }

    /// Stops a transfer. Returns `false` if there is no such transfer.
    pub async fn cancel(&self, transfer_id: &str) -> bool {
        let shared = &self.shared;
        shared.sending.cancel(transfer_id)
            || shared.receiving.cancel(transfer_id, &shared.server).await
    }

    /// Cancels all transfers and goes offline.
    pub async fn stop(self) {
        let cancel = async {
            let shared = &self.shared;
            shared.sending.cancel_all().await;
            shared.receiving.cancel_all(&shared.server).await;
        };
        if tokio::time::timeout(STOP_TIMEOUT, cancel).await.is_err() {
            tracing::warn!("not every transfer was cancelled in time");
        }
        self.shared.shutdown.cancel();
        self.shared.discovery.stop().await;
        self.shared.receiving.wait_for_answers().await;
        // The receiver is gone if the server stopped by itself.
        let _ = self.server_stop.send(());
        let stopped = async {
            self.shared.server.wait_stopped().await;
            let _ = self.task.await;
        };
        if tokio::time::timeout(STOP_TIMEOUT, stopped).await.is_err() {
            tracing::warn!("the server did not stop in time");
        }
    }
}

impl Shared {
    fn spawn_search(self: &Arc<Self>) {
        let shared = Arc::clone(self);
        tokio::spawn(async move {
            let search = async {
                shared.discovery.search().await;
                shared.publish_devices().await;
            };
            tokio::select! {
                () = shared.shutdown.cancelled() => {}
                () = search => {}
            }
        });
    }

    /// Reports the device list if it changed.
    async fn publish_devices(&self) {
        let devices = self.discovery.devices().await;
        {
            let mut current = self.devices.lock();
            if *current == devices {
                return;
            }
            current.clone_from(&devices);
        }
        self.emit(Event::Devices { devices });
    }

    fn emit(&self, event: Event) {
        // Nobody listens any more when the app is closing.
        let _ = self.events.send(event);
    }

    async fn check(self: Arc<Self>) {
        // Skip this check if the previous one is still running.
        let Ok(mut count) = self.checking.try_lock() else {
            return;
        };
        *count = count.wrapping_add(1);

        self.sending.stop_stalled();
        self.receiving.stop_stalled(&self.server).await;

        if self.discovery.follow_network().await {
            self.spawn_search();
        } else {
            self.discovery.check_devices().await;
        }
        self.publish_devices().await;
        if count.is_multiple_of(CHECKS_PER_ANNOUNCEMENT) {
            self.discovery.announce().await;
        }
    }

    async fn handle_server_event(&self, event: ServerEventV2) {
        match event {
            // The search also reaches this device, if it is connected to the network twice.
            ServerEventV2::Register { info, .. }
                if self.discovery.is_this_device(&info.fingerprint) => {}
            ServerEventV2::Register { ip, info } => {
                if let Some(handle) = self.discovery.handle().await {
                    handle.observe_inbound(inbound_device(ip, info)).await;
                }
                self.publish_devices().await;
            }
            ServerEventV2::PrepareUpload {
                session_id,
                ip,
                info,
                sender_fingerprint,
                files,
                decision_tx,
            } => {
                let peer = Peer::new(ip, &info, sender_fingerprint);
                self.receiving.offer(session_id, peer, files, decision_tx);
            }
            ServerEventV2::PrepareUploadAborted { session_id } => {
                self.receiving.withdraw(&session_id);
            }
            ServerEventV2::FileUpload {
                session_id,
                file,
                target_tx,
                ..
            } => self.receiving.save(&session_id, file, target_tx),
            ServerEventV2::SessionEnd { session_id, reason } => {
                self.receiving.end(&session_id, reason);
            }
            ServerEventV2::ListenerFailed { error } => {
                tracing::error!("this device can no longer receive files: {error}");
            }
            ServerEventV2::CancelReceived { ip, session_id } => {
                self.sending.cancelled_by(&ip.to_string(), &session_id);
            }
        }
    }

    async fn handle_discovery_event(&self, event: DiscoveryEvent) {
        match event {
            DiscoveryEvent::Discovered { .. } | DiscoveryEvent::Updated { .. } => {}
            DiscoveryEvent::Unreachable { device, error } => {
                tracing::debug!("{} cannot be reached: {error}", device.alias);
            }
            DiscoveryEvent::MulticastFailed => {
                tracing::warn!("multicast stopped working");
            }
        }
        self.publish_devices().await;
    }
}

async fn run(
    shared: Arc<Shared>,
    mut server_events: mpsc::Receiver<ServerEventV2>,
    mut discovery_events: mpsc::Receiver<DiscoveryEvent>,
) {
    let mut check = tokio::time::interval(CHECK_INTERVAL);
    check.set_missed_tick_behavior(MissedTickBehavior::Delay);
    // The first tick fires at once, but the search has only just started.
    check.tick().await;

    loop {
        tokio::select! {
            () = shared.shutdown.cancelled() => break,
            Some(event) = server_events.recv() => shared.handle_server_event(event).await,
            Some(event) = discovery_events.recv() => shared.handle_discovery_event(event).await,
            _ = check.tick() => {
                tokio::spawn(Arc::clone(&shared).check());
            }
        }
    }
}

async fn start_server(
    config: &NodeConfig,
    events: mpsc::Sender<ServerEventV2>,
) -> Result<(ServerHandle, oneshot::Sender<()>), NodeError> {
    match listen(config, config.port, events.clone()).await {
        Err(error) if is_port_used(&error) && config.port != 0 => {
            tracing::info!("port {} is in use, so a free port is used", config.port);
            listen(config, 0, events).await
        }
        result => result,
    }
    .map_err(|error| NodeError::Start {
        port: config.port,
        reason: format!("{error:#}"),
    })
}

async fn listen(
    config: &NodeConfig,
    port: u16,
    events: mpsc::Sender<ServerEventV2>,
) -> anyhow::Result<(ServerHandle, oneshot::Sender<()>)> {
    let (stop, stopped) = oneshot::channel();
    let server = start_with_port(
        port,
        Some(TlsConfig {
            cert: config.identity.certificate_pem().to_owned(),
            private_key: config.identity.private_key_pem().to_owned(),
        }),
        ClientInfo {
            alias: config.name.clone(),
            version: PROTOCOL_VERSION_V2.to_owned(),
            device_model: Some(system_name().to_owned()),
            device_type: Some(from_kind(config.kind)),
            token: config.identity.fingerprint().to_owned(),
        },
        None,
        Some(ServerConfigV2 {
            pin: None,
            // Files are checked while they are saved, before they get their final name.
            verify_checksums: false,
            event_tx: events,
        }),
        WebConfig::default(),
        stopped,
    )
    .await?;
    Ok((server, stop))
}

fn is_port_used(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .is_some_and(|error| error.kind() == io::ErrorKind::AddrInUse)
}

fn parse_address(address: &str) -> Result<(IpAddr, u16), NodeError> {
    let address = address.trim();
    if let Ok(ip) = address.parse() {
        return Ok((ip, DEFAULT_PORT));
    }
    address
        .parse::<SocketAddr>()
        .map(|address| (address.ip(), address.port()))
        .map_err(|_| NodeError::InvalidAddress(address.to_owned()))
}

fn system_name() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        "android" => "Android",
        "ios" => "iOS",
        other => other,
    }
}

/// Single steps of a cancelled transfer, to test them in an unusual order.
#[cfg(test)]
impl Node {
    /// Refuses the next files of a transfer, but does not tell the sender.
    pub(crate) async fn close_session(&self, id: &str) {
        self.shared.server.cancel_v2_session(id).await;
    }

    /// Tells the sender that its transfer was cancelled, although its offer has no answer yet.
    pub(crate) async fn cancel_early(&self, offer_id: &str) {
        self.shared.receiving.cancel_early(offer_id).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn start(name: &str) -> (Node, mpsc::UnboundedReceiver<Event>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let (sender, receiver) = mpsc::unbounded_channel();
        let config = NodeConfig {
            identity: Identity::load_or_create(dir.path()).unwrap(),
            name: name.to_owned(),
            kind: DeviceKind::Computer,
            port: 0,
            store: FileStore::new(dir.path().join("inbox")),
            trusted: Arc::new(TrustStore::load(dir.path()).unwrap()),
        };
        (Node::start(config, sender).await.unwrap(), receiver, dir)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn devices_see_each_other_and_notice_when_one_leaves() {
        let (desk, mut desk_events, _desk_dir) = start("Desk").await;
        let (phone, _phone_events, _phone_dir) = start("Phone").await;

        let found = desk
            .add_device(&format!("127.0.0.1:{}", phone.port()))
            .await
            .unwrap();

        assert_eq!(found.name, "Phone");
        assert!(desk.devices().iter().any(|device| device.id == found.id));
        assert!(matches!(
            desk_events.recv().await,
            Some(Event::Devices { .. })
        ));

        phone.stop().await;
        let is_listed = || desk.devices().iter().any(|device| device.id == found.id);
        // Requests that the phone sent before it left can still arrive during the first checks.
        for _ in 0..10 {
            desk.shared.discovery.check_devices().await;
            desk.shared.publish_devices().await;
            if !is_listed() {
                break;
            }
        }

        assert!(!is_listed());
        desk.stop().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn uses_another_port_when_the_first_one_is_taken() {
        let (first, _first_events, dir) = start("First").await;
        let (sender, _receiver) = mpsc::unbounded_channel();

        let second = Node::start(
            NodeConfig {
                identity: Identity::load_or_create(dir.path()).unwrap(),
                name: "Second".to_owned(),
                kind: DeviceKind::Computer,
                port: first.port(),
                store: FileStore::new(dir.path()),
                trusted: Arc::new(TrustStore::load(dir.path()).unwrap()),
            },
            sender,
        )
        .await
        .unwrap();

        assert_ne!(first.port(), second.port());
        second.stop().await;
        first.stop().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn explains_why_a_device_cannot_be_added() {
        let (node, _events, _dir) = start("Desk").await;
        let own = format!("127.0.0.1:{}", node.port());
        let unused = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .to_string();

        assert!(matches!(
            node.add_device("my phone").await,
            Err(NodeError::InvalidAddress(_))
        ));
        assert!(matches!(
            node.add_device(&own).await,
            Err(NodeError::ThisDevice(_))
        ));
        // The request to itself must not add this device to the list. Other tests run at the same time,
        // so the list can have other devices.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let is_own = |device: &Device| node.shared.discovery.is_this_device(&device.id);
        assert!(!node.devices().iter().any(is_own));
        assert!(matches!(
            node.add_device(&unused).await,
            Err(NodeError::NoAnswer(_))
        ));
        node.stop().await;
    }

    #[test]
    fn reads_addresses_with_and_without_a_port() {
        let ip: IpAddr = "192.168.1.20".parse().unwrap();

        assert_eq!(parse_address(" 192.168.1.20 ").unwrap(), (ip, 53317));
        assert_eq!(parse_address("192.168.1.20:4000").unwrap(), (ip, 4000));
    }
}
