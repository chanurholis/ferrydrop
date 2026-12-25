//! Opens and closes the page.

use std::{
    io,
    net::Ipv4Addr,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use ferrydrop_core::{
    Event, FileStore, LocalFile, Problem, ProblemKind, SharingEnd, network,
    outgoing::{self, UnreadableError},
    storage::StorageError,
    text::clean_name,
};
use parking_lot::Mutex;
use qrcode::{QrCode, render::svg};
use tokio::{
    net::TcpListener,
    sync::{Semaphore, mpsc},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{listener::LimitedListener, server};

/// Close the page when nobody used it for this long.
pub(crate) const UNUSED_AFTER: Duration = Duration::from_secs(10 * 60);

/// Close the page after this many wrong PINs, so that nobody can try them all.
const MAX_WRONG_PINS: u32 = 5;

/// Stops one browser from using all memory with many connections.
const MAX_TRANSFERS: usize = 8;

/// How long running transfers may take to notice that sharing stopped.
const STOP_TIMEOUT: Duration = Duration::from_secs(2);

const QR_SIZE: u32 = 240;

/// What to share.
pub struct SharingConfig {
    /// The name of this device, shown on the page.
    pub name: String,
    /// The files and folders that the browser can download. This can be empty.
    pub files: Vec<PathBuf>,
    /// Where uploaded files are saved.
    pub store: FileStore,
    /// The PIN that the browser has to enter.
    pub pin: Option<String>,
    /// The port to listen on. If another program uses it, a free port is used instead.
    pub port: u16,
}

/// Why sharing could not start.
#[derive(Debug, thiserror::Error)]
pub enum SharingError {
    /// This device has no address in a local network.
    #[error("this device is not connected to a local network")]
    NoNetwork,
    /// A file cannot be shared.
    #[error("{0}")]
    Unreadable(#[from] UnreadableError),
    /// The files could not be listed.
    #[error("cannot read the files: {0}")]
    Read(String),
    /// The page could not be served.
    #[error("cannot listen on port {port}: {source}")]
    Listen {
        /// The port that was tried.
        port: u16,
        /// The reason.
        source: io::Error,
    },
}

impl From<&SharingError> for Problem {
    fn from(error: &SharingError) -> Self {
        let (kind, detail) = match error {
            SharingError::NoNetwork => (ProblemKind::NoNetwork, String::new()),
            SharingError::Unreadable(error) => return error.into(),
            SharingError::Read(reason) => (ProblemKind::CannotRead, reason.clone()),
            SharingError::Listen { port, source } => {
                (ProblemKind::PortUnavailable, format!("{port}: {source}"))
            }
        };
        Self::new(kind, detail, error)
    }
}

/// A link to the page.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Link {
    /// The address to open in a browser.
    pub url: String,
    /// The same address as a QR code, in the SVG format.
    pub qr_code: String,
}

/// The page for browsers. It is open until it is stopped, or until nobody uses it any more.
pub struct Sharing {
    links: Vec<Link>,
    share: Arc<Share>,
    task: JoinHandle<()>,
}

/// Everything the page needs while it is open.
pub(crate) struct Share {
    pub(crate) name: String,
    pub(crate) files: Vec<LocalFile>,
    pub(crate) store: FileStore,
    pub(crate) pin: Option<String>,
    /// The first part of every path. Without it, nothing can be opened.
    pub(crate) base: String,
    /// Proves that a browser entered the PIN.
    pub(crate) session: String,
    pub(crate) events: mpsc::UnboundedSender<Event>,
    pub(crate) transfers: Arc<Semaphore>,
    pub(crate) closed: CancellationToken,
    wrong_pins: Mutex<u32>,
    last_use: Mutex<Instant>,
    end: Mutex<SharingEnd>,
    /// The bytes that running uploads still need.
    reserved: Mutex<u64>,
}

impl Sharing {
    /// Opens the page. What happens is reported to `events`.
    pub async fn start(
        config: SharingConfig,
        events: mpsc::UnboundedSender<Event>,
    ) -> Result<Self, SharingError> {
        let addresses = network::local_addresses();
        if addresses.is_empty() {
            return Err(SharingError::NoNetwork);
        }
        Self::start_at(config, events, &addresses, UNUSED_AFTER).await
    }

    pub(crate) async fn start_at(
        config: SharingConfig,
        events: mpsc::UnboundedSender<Event>,
        addresses: &[Ipv4Addr],
        unused_after: Duration,
    ) -> Result<Self, SharingError> {
        // Reading many files can take a while.
        let files = tokio::task::spawn_blocking(|| outgoing::collect(config.files))
            .await
            .map_err(|error| SharingError::Read(error.to_string()))??;
        let listener = listen(config.port).await?;
        let port = listener
            .local_addr()
            .map_err(|source| SharingError::Listen {
                port: config.port,
                source,
            })?
            .port();

        let share = Arc::new(Share {
            name: clean_name(&config.name),
            files,
            store: config.store,
            pin: config
                .pin
                .map(|pin| pin.trim().to_owned())
                .filter(|pin| !pin.is_empty()),
            base: format!("/{}", Uuid::new_v4().simple()),
            session: Uuid::new_v4().simple().to_string(),
            events,
            transfers: Arc::new(Semaphore::new(MAX_TRANSFERS)),
            closed: CancellationToken::new(),
            wrong_pins: Mutex::default(),
            last_use: Mutex::new(Instant::now()),
            end: Mutex::new(SharingEnd::Stopped),
            reserved: Mutex::default(),
        });
        let links = addresses
            .iter()
            .map(|address| Link::new(format!("http://{address}:{port}{}", share.base)))
            .collect();
        let task = tokio::spawn(run(Arc::clone(&share), listener, unused_after));
        Ok(Self { links, share, task })
    }

    /// The links to the page, one for each network of this device. The most useful one is first.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// Whether the page was closed.
    pub fn is_closed(&self) -> bool {
        self.share.closed.is_cancelled()
    }

    /// Closes the page and stops its transfers.
    pub async fn stop(self) {
        self.share.close(SharingEnd::Stopped);
        if let Err(error) = self.task.await {
            tracing::error!("the page for browsers stopped: {error}");
        }
    }
}

impl Link {
    fn new(url: String) -> Self {
        let qr_code = QrCode::new(&url).map(|code| {
            code.render::<svg::Color<'_>>()
                .min_dimensions(QR_SIZE, QR_SIZE)
                .build()
        });
        Self {
            // This cannot fail, because the link is much shorter than the limit of a QR code.
            qr_code: qr_code.unwrap_or_default(),
            url,
        }
    }
}

impl Share {
    /// Closes the page. Only the first reason counts.
    pub(crate) fn close(&self, reason: SharingEnd) {
        let mut end = self.end.lock();
        if !self.closed.is_cancelled() {
            *end = reason;
            self.closed.cancel();
        }
    }

    /// Notes that somebody uses the page.
    pub(crate) fn touch(&self) {
        *self.last_use.lock() = Instant::now();
    }

    /// Checks a PIN, and closes the page after too many wrong ones.
    pub(crate) fn check_pin(&self, pin: &str) -> bool {
        // The lock makes sure that many guesses at the same time are counted one by one.
        let mut wrong_pins = self.wrong_pins.lock();
        if *wrong_pins >= MAX_WRONG_PINS {
            return false;
        }
        if self.pin.as_deref() == Some(pin.trim()) {
            return true;
        }
        *wrong_pins += 1;
        if *wrong_pins >= MAX_WRONG_PINS {
            self.close(SharingEnd::WrongPin);
        }
        false
    }

    /// Keeps space on the disk for an upload, so that uploads at the same time cannot fill it.
    pub(crate) fn reserve(&self, bytes: u64) -> Result<(), StorageError> {
        let mut reserved = self.reserved.lock();
        let needed = reserved.saturating_add(bytes);
        self.store.check_space(needed)?;
        *reserved = needed;
        Ok(())
    }

    /// These bytes were written, or are not needed any more.
    pub(crate) fn release(&self, bytes: u64) {
        let mut reserved = self.reserved.lock();
        *reserved = reserved.saturating_sub(bytes);
    }

    /// Running transfers count as use, but only while data moves.
    fn is_unused(&self, unused_after: Duration) -> bool {
        self.last_use.lock().elapsed() >= unused_after
    }
}

async fn listen(port: u16) -> Result<TcpListener, SharingError> {
    let listener = match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await {
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).await
        }
        result => result,
    };
    listener.map_err(|source| SharingError::Listen { port, source })
}

async fn run(share: Arc<Share>, listener: TcpListener, unused_after: Duration) {
    let listener = LimitedListener::new(listener);
    let server = axum::serve(listener, server::routes(Arc::clone(&share)))
        .with_graceful_shutdown(share.closed.clone().cancelled_owned())
        .into_future();
    tokio::select! {
        result = server => {
            if let Err(error) = result {
                tracing::error!("the page for browsers stopped: {error}");
            }
        }
        () = watch(&share, unused_after) => {
            tracing::warn!("a browser kept its connection open");
        }
    }

    share.closed.cancel();
    let reason = *share.end.lock();
    // Nobody listens any more when the app is closing.
    let _ = share.events.send(Event::SharingEnded { reason });
}

/// Closes the page when nobody uses it. Returns when the connections had enough time to end.
async fn watch(share: &Share, unused_after: Duration) {
    // Checking often keeps the real time close to the limit.
    let mut check = tokio::time::interval(unused_after / 20);
    loop {
        tokio::select! {
            () = share.closed.cancelled() => break,
            _ = check.tick() => {
                if share.is_unused(unused_after) {
                    share.close(SharingEnd::Unused);
                }
            }
        }
    }
    tokio::time::sleep(STOP_TIMEOUT).await;
}
