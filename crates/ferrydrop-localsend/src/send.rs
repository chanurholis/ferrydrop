//! Sends files, texts and links to other devices.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use bytes::Bytes;
use ferrydrop_core::{
    Direction, Event, Identity, LocalFile, Problem, ProblemKind, Tracker, Transfer, TransferState,
    outgoing,
};
use futures_util::StreamExt;
use localsend::{
    discovery::HttpChannel,
    http::{
        client::{ClientError, LsHttpClientV2},
        dto_v2::{PrepareUploadRequestDtoV2, PrepareUploadResponseDtoV2, RegisterDtoV2},
    },
    model::transfer::{FileContent, FileDto, FileMetadata},
    reqwest::Body,
};
use parking_lot::Mutex;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{node::NodeError, receive::MAX_MESSAGE_BYTES};

/// A receiver that takes no data for this long is gone.
const STALLED_AFTER: Duration = Duration::from_secs(60);

/// How long to wait for the receiver when a transfer is cancelled, and for its reason when it stops a
/// transfer.
const CANCEL_TIMEOUT: Duration = Duration::from_secs(1);

/// What to send.
#[derive(Clone, Debug)]
pub enum Content {
    /// Files and folders on this device.
    Files(Vec<PathBuf>),
    /// A text or a link.
    Text(String),
}

/// The device to send to.
pub(crate) struct Target {
    pub(crate) name: String,
    pub(crate) fingerprint: String,
    pub(crate) channel: HttpChannel,
}

/// Content that is ready to be sent.
pub(crate) struct Package {
    is_text: bool,
    files: HashMap<String, FileDto>,
    sources: HashMap<String, FileContent>,
}

/// Everything this device is sending.
pub(crate) struct Sending {
    identity: Identity,
    info: RegisterDtoV2,
    events: mpsc::UnboundedSender<Event>,
    transfers: Arc<Mutex<HashMap<String, Outgoing>>>,
}

struct Outgoing {
    tracker: Tracker,
    connection: Arc<Connection>,
    cancel: CancellationToken,
    session: Option<String>,
    /// A session that the receiver cancelled before its answer to the offer arrived.
    cancelled_early: Option<String>,
    stopped_by: StoppedBy,
}

/// How to talk to the receiver.
struct Connection {
    client: LsHttpClientV2,
    channel: HttpChannel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StoppedBy {
    Nobody,
    User,
    Receiver,
    Silence,
}

impl Package {
    /// Reads the size and type of everything that will be sent.
    pub(crate) fn new(content: Content) -> Result<Self, NodeError> {
        let mut package = Self {
            is_text: matches!(content, Content::Text(_)),
            files: HashMap::new(),
            sources: HashMap::new(),
        };
        match content {
            Content::Files(paths) => {
                for file in outgoing::collect(paths)? {
                    package.add_file(file);
                }
            }
            Content::Text(text) => package.add_text(text),
        }

        if package.files.is_empty() {
            return Err(NodeError::NothingToSend);
        }
        Ok(package)
    }

    fn add_file(&mut self, file: LocalFile) {
        self.add(
            FileDto {
                id: Uuid::new_v4().to_string(),
                file_name: file.name,
                size: file.size,
                file_type: file_type(&file.path),
                sha256: None,
                preview: None,
                metadata: FileMetadata::from_path(&file.path),
            },
            FileContent::Path(file.path),
        );
    }

    fn add_text(&mut self, text: String) {
        if text.is_empty() {
            return;
        }

        let bytes = Bytes::from(text.clone().into_bytes());
        let (sender, content) = mpsc::channel(1);
        let size = bytes.len() as u64;
        // The channel is new and has room for one item, so this cannot fail.
        let _ = sender.try_send(bytes);
        self.add(
            FileDto {
                id: Uuid::new_v4().to_string(),
                file_name: "message.txt".to_owned(),
                size,
                file_type: "text/plain".to_owned(),
                sha256: None,
                preview: (text.len() <= MAX_MESSAGE_BYTES).then_some(text),
                metadata: None,
            },
            FileContent::Stream(content),
        );
    }

    fn add(&mut self, file: FileDto, source: FileContent) {
        self.sources.insert(file.id.clone(), source);
        self.files.insert(file.id.clone(), file);
    }

    fn total_bytes(&self) -> u64 {
        self.files.values().map(|file| file.size).sum()
    }

    fn is_message(&self) -> bool {
        self.files.values().all(|file| file.preview.is_some())
    }
}

impl Sending {
    pub(crate) fn new(
        identity: Identity,
        info: RegisterDtoV2,
        events: mpsc::UnboundedSender<Event>,
    ) -> Self {
        Self {
            identity,
            info,
            events,
            transfers: Arc::default(),
        }
    }

    /// Starts sending and returns the id of the transfer.
    pub(crate) fn start(
        &self,
        target: Target,
        package: Package,
        pin: Option<String>,
    ) -> Result<String, NodeError> {
        // The certificate of the other device must match, or nothing is sent.
        let client = LsHttpClientV2::try_new(
            self.identity.private_key_pem(),
            self.identity.certificate_pem(),
            Some(target.fingerprint),
            None,
        )
        .map_err(|error| NodeError::Send(error.to_string()))?;

        let connection = Arc::new(Connection {
            client,
            channel: target.channel,
        });

        let id = Uuid::new_v4().to_string();
        let cancel = CancellationToken::new();
        let tracker = Tracker::new(
            Transfer {
                id: id.clone(),
                direction: Direction::Send,
                peer: target.name,
                state: TransferState::Waiting,
                is_text: package.is_text,
                files_total: package.files.len(),
                files_done: 0,
                bytes_total: package.total_bytes(),
                bytes_done: 0,
                bytes_per_second: 0,
                saved: Vec::new(),
                error: None,
            },
            self.events.clone(),
        );
        self.transfers.lock().insert(
            id.clone(),
            Outgoing {
                tracker,
                connection: Arc::clone(&connection),
                cancel: cancel.clone(),
                session: None,
                cancelled_early: None,
                stopped_by: StoppedBy::Nobody,
            },
        );

        let job = Job {
            id: id.clone(),
            connection,
            info: self.info.clone(),
            pin,
            cancel,
            transfers: Arc::clone(&self.transfers),
        };
        tokio::spawn(job.run(package));
        Ok(id)
    }

    /// Stops sending. Returns `false` if there is no such transfer.
    pub(crate) fn cancel(&self, id: &str) -> bool {
        let mut transfers = self.transfers.lock();
        let Some(transfer) = transfers.get_mut(id) else {
            return false;
        };
        if transfer.stopped_by != StoppedBy::Nobody {
            return true;
        }
        transfer.stopped_by = StoppedBy::User;

        let cancel = transfer.cancel.clone();
        match transfer.session.clone() {
            // Tell the receiver before the connection is cut. Otherwise it reports a failure instead
            // of a cancelled transfer.
            Some(session) => {
                let connection = Arc::clone(&transfer.connection);
                tokio::spawn(async move {
                    connection.tell_receiver(&session).await;
                    cancel.cancel();
                });
            }
            None => cancel.cancel(),
        }
        true
    }

    /// Stops everything and waits until the receivers know.
    pub(crate) async fn cancel_all(&self) {
        let running: Vec<String> = self.transfers.lock().keys().cloned().collect();
        for id in running {
            self.cancel(&id);
        }
        while !self.transfers.lock().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// The receiver stopped the transfer.
    pub(crate) fn cancelled_by(&self, host: &str, session: &str) {
        let mut transfers = self.transfers.lock();
        let to_host = |transfer: &&mut Outgoing| transfer.connection.channel.host == host;
        for transfer in transfers.values_mut().filter(to_host) {
            match transfer.session.as_deref() {
                Some(known) if known == session => transfer.stop(StoppedBy::Receiver),
                Some(_) => {}
                None => transfer.cancelled_early = Some(session.to_owned()),
            }
        }
    }

    /// Ends transfers whose receiver is gone.
    pub(crate) fn stop_stalled(&self) {
        for transfer in self.transfers.lock().values_mut() {
            let running = transfer.tracker.transfer().state == TransferState::Running;
            if running && transfer.tracker.idle() > STALLED_AFTER {
                transfer.stop(StoppedBy::Silence);
            }
        }
    }
}

impl Outgoing {
    fn stop(&mut self, by: StoppedBy) {
        if self.stopped_by == StoppedBy::Nobody {
            self.stopped_by = by;
            self.cancel.cancel();
        }
    }
}

impl Connection {
    async fn tell_receiver(&self, session: &str) {
        let Self { client, channel } = self;
        let request = client.cancel(channel.protocol, &channel.host, channel.port, session);
        match tokio::time::timeout(CANCEL_TIMEOUT, request).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::debug!("the receiver was not told: {error}"),
            Err(_) => tracing::debug!("the receiver was not told in time"),
        }
    }
}

/// How a transfer ended without an error.
enum Outcome {
    Sent,
    Refused,
}

/// Sends one package in the background.
struct Job {
    id: String,
    connection: Arc<Connection>,
    info: RegisterDtoV2,
    pin: Option<String>,
    cancel: CancellationToken,
    transfers: Arc<Mutex<HashMap<String, Outgoing>>>,
}

impl Job {
    async fn run(self, package: Package) {
        let result = self.send(package).await;
        if result.is_err() {
            self.wait_for_reason().await;
        }

        let Some(mut transfer) = self.transfers.lock().remove(&self.id) else {
            return;
        };
        let state = match result {
            Ok(Outcome::Sent) => TransferState::Done,
            Ok(Outcome::Refused) => TransferState::Refused,
            Err(error) => {
                let knows = matches!(transfer.stopped_by, StoppedBy::User | StoppedBy::Receiver);
                if let Some(session) = transfer.session.as_deref().filter(|_| !knows) {
                    self.connection.tell_receiver(session).await;
                }
                match transfer.stopped_by {
                    StoppedBy::User | StoppedBy::Receiver => TransferState::Cancelled,
                    StoppedBy::Silence => {
                        transfer.tracker.file_failed(Problem::silent());
                        TransferState::Failed
                    }
                    StoppedBy::Nobody => {
                        transfer.tracker.file_failed(self.explain(&error));
                        TransferState::Failed
                    }
                }
            }
        };
        transfer.tracker.finish(state);
    }

    /// A receiver that cancels closes its session, and also sends a message about it. The message can
    /// arrive after the next file was refused, so wait for it before this counts as a failure.
    async fn wait_for_reason(&self) {
        let accepted = self
            .transfers
            .lock()
            .get(&self.id)
            .is_some_and(|transfer| transfer.session.is_some());
        if accepted {
            let _ = tokio::time::timeout(CANCEL_TIMEOUT, self.cancel.cancelled()).await;
        }
    }

    async fn send(&self, mut package: Package) -> Result<Outcome, ClientError> {
        let Connection { client, channel } = &*self.connection;
        let is_message = package.is_message();
        let request = PrepareUploadRequestDtoV2 {
            info: self.info.clone(),
            files: package.files.clone(),
        };
        let answer = client
            .prepare_upload(
                channel.protocol,
                &channel.host,
                channel.port,
                None,
                request,
                self.pin.as_deref(),
                self.cancel.clone(),
            )
            .await;
        let answer = match answer {
            Ok(answer) => answer.response,
            Err(ClientError::StatusCode(error)) if error.status == 403 => {
                return Ok(Outcome::Refused);
            }
            Err(error) => return Err(error),
        };
        // A receiver that needs no files has either shown the message or refused every file.
        let Some(answer) = answer else {
            return Ok(if is_message {
                Outcome::Sent
            } else {
                Outcome::Refused
            });
        };

        let accepted = self.begin(&answer, &package.files);
        for file in accepted {
            let (Some(source), Some(token)) =
                (package.sources.remove(&file.id), answer.files.get(&file.id))
            else {
                continue;
            };
            client
                .upload(
                    channel.protocol,
                    &channel.host,
                    channel.port,
                    None,
                    &answer.session_id,
                    &file.id,
                    token,
                    self.body(source),
                    self.cancel.clone(),
                )
                .await?;
            self.update(|transfer| transfer.tracker.file_done(None));
        }
        Ok(Outcome::Sent)
    }

    /// Notes which files the receiver wants, and returns them sorted by name.
    fn begin(
        &self,
        answer: &PrepareUploadResponseDtoV2,
        files: &HashMap<String, FileDto>,
    ) -> Vec<FileDto> {
        let mut accepted: Vec<FileDto> = answer
            .files
            .keys()
            .filter_map(|id| files.get(id))
            .cloned()
            .collect();
        accepted.sort_by(|first, second| first.file_name.cmp(&second.file_name));

        let bytes: u64 = accepted.iter().map(|file| file.size).sum();
        self.update(|transfer| {
            transfer.session = Some(answer.session_id.clone());
            transfer.tracker.start(accepted.len(), bytes);
            if transfer.cancelled_early == transfer.session {
                transfer.stop(StoppedBy::Receiver);
            }
        });
        accepted
    }

    fn body(&self, source: FileContent) -> Body {
        let id = self.id.clone();
        let transfers = Arc::clone(&self.transfers);
        Body::wrap_stream(source.into_stream().inspect(move |chunk| {
            if let (Ok(chunk), Some(transfer)) = (chunk, transfers.lock().get_mut(&id)) {
                transfer.tracker.add_bytes(chunk.len() as u64);
            }
        }))
    }

    fn update(&self, change: impl FnOnce(&mut Outgoing)) {
        if let Some(transfer) = self.transfers.lock().get_mut(&self.id) {
            change(transfer);
        }
    }

    fn explain(&self, error: &ClientError) -> Problem {
        tracing::debug!("sending failed: {error:?}");
        let (kind, message) = match error {
            ClientError::StatusCode(error) => match error.status {
                401 if self.pin.is_some() => (ProblemKind::WrongPin, "the PIN is wrong"),
                401 => (ProblemKind::PinNeeded, "the other device asks for a PIN"),
                409 => (
                    ProblemKind::Busy,
                    "the other device is busy with another transfer",
                ),
                429 => (
                    ProblemKind::TooManyAttempts,
                    "too many attempts; wait a moment and try again",
                ),
                status => {
                    let message = format!("the other device answered with error {status}");
                    return Problem::new(ProblemKind::BadAnswer, status, message);
                }
            },
            error if error.is_unreachable() => (
                ProblemKind::Unreachable,
                "the other device cannot be reached",
            ),
            error => {
                let message = format!("the connection failed: {error}");
                return Problem::new(ProblemKind::ConnectionFailed, error, message);
            }
        };
        Problem::new(kind, "", message)
    }
}

fn file_type(path: &Path) -> String {
    mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string()
}

#[cfg(test)]
mod tests {
    use std::{fs, time::Instant};

    use ferrydrop_core::{DeviceKind, FileStore, Trust, TrustStore, TrustedDevice};

    use super::*;
    use crate::{Node, NodeConfig};

    struct Side {
        node: Node,
        id: String,
        trusted: Arc<TrustStore>,
        events: mpsc::UnboundedReceiver<Event>,
        dir: tempfile::TempDir,
    }

    impl Side {
        async fn new(name: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let (sender, events) = mpsc::unbounded_channel();
            let config = NodeConfig {
                identity: Identity::load_or_create(dir.path()).unwrap(),
                name: name.to_owned(),
                kind: DeviceKind::Computer,
                port: 0,
                store: FileStore::new(dir.path().join("inbox")),
                trusted: Arc::new(TrustStore::load(dir.path()).unwrap()),
            };
            let trusted = Arc::clone(&config.trusted);
            Self {
                trusted,
                id: config.identity.fingerprint().to_owned(),
                node: Node::start(config, sender).await.unwrap(),
                events,
                dir,
            }
        }

        async fn next(&mut self) -> Event {
            let event = tokio::time::timeout(Duration::from_secs(20), self.events.recv());
            event.await.unwrap().unwrap()
        }

        async fn answer(&mut self, accept: bool) {
            let offer = self.offer().await;
            assert!(self.node.answer(&offer, accept));
        }

        /// Waits for an offer and returns its id, which is also the id of the session.
        async fn offer(&mut self) -> String {
            loop {
                if let Event::Offer { offer } = self.next().await {
                    return offer.id;
                }
            }
        }

        /// Waits until some data was transferred.
        async fn running(&mut self) -> Transfer {
            self.transfer(|transfer| transfer.bytes_done > 0).await
        }

        async fn finished(&mut self) -> Transfer {
            self.transfer(|transfer| transfer.state.is_final()).await
        }

        async fn transfer(&mut self, wanted: impl Fn(&Transfer) -> bool) -> Transfer {
            loop {
                if let Event::Transfer { transfer } = self.next().await
                    && wanted(&transfer)
                {
                    return transfer;
                }
            }
        }

        fn file(&self, name: &str, content: &[u8]) -> PathBuf {
            let path = self.dir.path().join(name);
            fs::write(&path, content).unwrap();
            path
        }

        /// Creates a file that is big enough to be stopped while it is sent.
        fn big_file(&self) -> PathBuf {
            let path = self.dir.path().join("big.bin");
            fs::File::create(&path).unwrap().set_len(1 << 30).unwrap();
            path
        }
    }

    async fn pair() -> (Side, Side, String) {
        let desk = Side::new("Desk").await;
        let phone = Side::new("Phone").await;
        let address = format!("127.0.0.1:{}", phone.node.port());
        let id = desk.node.add_device(&address).await.unwrap().id;
        (desk, phone, id)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sends_many_files_without_changing_them() {
        let (mut desk, mut phone, id) = pair().await;
        let big: Vec<u8> = (0..5_000_000_u32)
            .map(|number| (number % 251) as u8)
            .collect();
        let paths = vec![
            desk.file("big.bin", &big),
            desk.file("empty.txt", b""),
            desk.file("foto é.txt", b"hello"),
        ];

        desk.node
            .send(&id, Content::Files(paths), None)
            .await
            .unwrap();
        phone.answer(true).await;
        let (sent, received) = tokio::join!(desk.finished(), phone.finished());

        assert_eq!(sent.state, TransferState::Done);
        assert_eq!(received.state, TransferState::Done);
        assert_eq!((sent.files_done, sent.bytes_done), (3, 5_000_005));
        assert_eq!(received.saved.len(), 3);
        let inbox = phone.dir.path().join("inbox");
        assert!(fs::read(inbox.join("big.bin")).unwrap() == big);
        assert_eq!(fs::read(inbox.join("empty.txt")).unwrap(), b"");
        assert_eq!(fs::read(inbox.join("foto é.txt")).unwrap(), b"hello");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sends_a_folder_with_its_structure() {
        let (mut desk, mut phone, id) = pair().await;
        let folder = desk.dir.path().join("photos");
        fs::create_dir_all(folder.join("2026")).unwrap();
        fs::write(folder.join("2026").join("a.jpg"), "a").unwrap();
        fs::write(folder.join("b.jpg"), "bb").unwrap();

        let content = Content::Files(vec![folder]);
        desk.node.send(&id, content, None).await.unwrap();
        phone.answer(true).await;

        assert_eq!(desk.finished().await.state, TransferState::Done);
        let received = phone.dir.path().join("inbox").join("photos");
        assert_eq!(fs::read(received.join("2026").join("a.jpg")).unwrap(), b"a");
        assert_eq!(fs::read(received.join("b.jpg")).unwrap(), b"bb");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_trusted_device_does_not_need_an_answer() {
        let (mut desk, mut phone, id) = pair().await;
        let trusted = TrustedDevice {
            id: desk.id.clone(),
            name: "Desk".to_owned(),
        };
        phone.trusted.add(trusted).unwrap();

        let content = Content::Files(vec![desk.file("a.txt", b"hello")]);
        desk.node.send(&id, content, None).await.unwrap();

        assert_eq!(desk.finished().await.state, TransferState::Done);
        assert_eq!(phone.finished().await.saved.len(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn warns_about_another_device_with_a_trusted_name() {
        let (desk, mut phone, id) = pair().await;
        let trusted = TrustedDevice {
            id: "OTHER".to_owned(),
            name: "Desk".to_owned(),
        };
        phone.trusted.add(trusted).unwrap();

        let content = Content::Files(vec![desk.file("a.txt", b"hello")]);
        desk.node.send(&id, content, None).await.unwrap();

        loop {
            if let Event::Offer { offer } = phone.next().await {
                assert_eq!(offer.trust, Trust::Changed);
                break;
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sends_a_link_without_an_offer() {
        let (mut desk, mut phone, id) = pair().await;
        let link = "https://example.com/?q=1".to_owned();

        desk.node
            .send(&id, Content::Text(link.clone()), None)
            .await
            .unwrap();

        assert_eq!(desk.finished().await.state, TransferState::Done);
        loop {
            if let Event::Message { sender, text, .. } = phone.next().await {
                assert_eq!((sender.name.as_str(), text), ("Desk", link));
                break;
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_receiver_can_leave_right_after_a_message() {
        let (mut desk, mut phone, id) = pair().await;

        desk.node
            .send(&id, Content::Text("hello".to_owned()), None)
            .await
            .unwrap();
        while !matches!(phone.next().await, Event::Message { .. }) {}
        phone.node.stop().await;

        assert_eq!(desk.finished().await.state, TransferState::Done);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_receiver_can_leave_right_after_a_file() {
        let (mut desk, mut phone, id) = pair().await;
        let content = Content::Files(vec![desk.file("a.txt", b"hello")]);

        desk.node.send(&id, content, None).await.unwrap();
        phone.answer(true).await;
        assert_eq!(phone.finished().await.state, TransferState::Done);
        phone.node.stop().await;

        assert_eq!(desk.finished().await.state, TransferState::Done);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reports_a_refusal() {
        let (mut desk, mut phone, id) = pair().await;
        let path = desk.file("a.txt", b"hello");

        desk.node
            .send(&id, Content::Files(vec![path]), None)
            .await
            .unwrap();
        phone.answer(false).await;

        assert_eq!(desk.finished().await.state, TransferState::Refused);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_sender_can_cancel() {
        let (mut desk, mut phone, id) = pair().await;
        let content = Content::Files(vec![desk.big_file()]);
        let transfer = desk.node.send(&id, content, None).await.unwrap();
        phone.answer(true).await;
        phone.running().await;

        let start = Instant::now();
        assert!(desk.node.cancel(&transfer).await);
        let (sent, received) = tokio::join!(desk.finished(), phone.finished());

        assert_eq!(sent.state, TransferState::Cancelled);
        assert_eq!(received.state, TransferState::Cancelled);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(
            fs::read_dir(phone.dir.path().join("inbox"))
                .unwrap()
                .count(),
            0
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_receiver_can_cancel() {
        let (mut desk, mut phone, id) = pair().await;
        let content = Content::Files(vec![desk.big_file()]);
        desk.node.send(&id, content, None).await.unwrap();
        phone.answer(true).await;
        let transfer = phone.running().await;

        let start = Instant::now();
        assert!(phone.node.cancel(&transfer.id).await);
        let (sent, received) = tokio::join!(desk.finished(), phone.finished());

        assert_eq!(received.state, TransferState::Cancelled);
        assert_eq!(sent.state, TransferState::Cancelled);
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(
            fs::read_dir(phone.dir.path().join("inbox"))
                .unwrap()
                .count(),
            0
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn waits_for_the_reason_when_the_receiver_refuses_the_next_file() {
        let (mut desk, mut phone, id) = pair().await;
        let files = (0..200).map(|number| desk.file(&format!("{number}.txt"), b"hello"));
        let content = Content::Files(files.collect());
        desk.node.send(&id, content, None).await.unwrap();
        phone.answer(true).await;
        let transfer = phone.running().await;

        phone.node.close_session(&transfer.id).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(phone.node.cancel(&transfer.id).await);

        assert_eq!(desk.finished().await.state, TransferState::Cancelled);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_receiver_can_cancel_before_its_answer_arrives() {
        let (mut desk, mut phone, id) = pair().await;
        let content = Content::Files(vec![desk.big_file()]);
        desk.node.send(&id, content, None).await.unwrap();

        let session = phone.offer().await;
        desk.node.cancelled_by("127.0.0.1", &session);
        assert!(phone.node.answer(&session, true));

        assert_eq!(desk.finished().await.state, TransferState::Cancelled);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn explains_what_cannot_be_sent() {
        let (desk, _phone, id) = pair().await;
        let missing = Content::Files(vec![desk.dir.path().join("missing")]);
        let empty = Content::Text(String::new());
        let text = Content::Text("hello".to_owned());

        assert!(matches!(
            desk.node.send(&id, missing, None).await,
            Err(NodeError::Unreadable(_))
        ));
        assert!(matches!(
            desk.node.send(&id, empty, None).await,
            Err(NodeError::NothingToSend)
        ));
        assert!(matches!(
            desk.node.send("nobody", text, None).await,
            Err(NodeError::UnknownDevice)
        ));
    }
}
