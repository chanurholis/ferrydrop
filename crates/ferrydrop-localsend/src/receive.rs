//! Receives files from other devices.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use bytes::Bytes;
use ferrydrop_core::{
    Direction, Event, FileInfo, FileStore, Identity, IncomingFile, Offer, OfferedFile, Problem,
    ProblemKind, Sender, Tracker, Transfer, TransferState, Trust, TrustStore,
    incoming::IncomingError, storage::safe_path, text::clean_name,
};
use localsend::{
    http::{
        client::LsHttpClientV2,
        dto_v2::RegisterDtoV2,
        server::{
            PeerIp, ServerHandle,
            common::save::FileUploadTarget,
            v2::{PrepareUploadDecisionV2, SessionEndReasonV2},
        },
    },
    model::{discovery::ProtocolType, transfer::FileDto},
};
use parking_lot::Mutex;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

/// Longer texts are saved as a file.
pub(crate) const MAX_MESSAGE_BYTES: usize = 16 * 1024;

/// More than a person would send.
const MAX_MESSAGES_PER_MINUTE: usize = 60;

/// Stops a sender from filling the memory with a huge file list.
const MAX_FILES: usize = 10_000;

/// A sender that is silent for this long is gone.
const STALLED_AFTER: Duration = Duration::from_secs(60);

/// How long to wait for the sender when a transfer is cancelled.
const CANCEL_TIMEOUT: Duration = Duration::from_secs(1);
/// How long an answer may take to reach the sender.
const ANSWER_TIME: Duration = Duration::from_millis(500);

const CHUNKS_IN_MEMORY: usize = 16;

/// The device that wants to send something, and how to reach it.
pub(crate) struct Peer {
    sender: Sender,
    port: u16,
    protocol: ProtocolType,
}

impl Peer {
    pub(crate) fn new(ip: PeerIp, info: &RegisterDtoV2, fingerprint: Option<String>) -> Self {
        Self {
            sender: Sender {
                name: clean_name(&info.alias),
                id: fingerprint,
                address: ip.to_string(),
            },
            port: info.port,
            protocol: info.protocol,
        }
    }
}

/// Everything this device is receiving.
pub(crate) struct Receiving {
    identity: Identity,
    store: FileStore,
    trusted: Arc<TrustStore>,
    events: mpsc::UnboundedSender<Event>,
    offers: Mutex<HashMap<String, WaitingOffer>>,
    sessions: Arc<Mutex<HashMap<String, Session>>>,
    last_answer: Arc<Mutex<Option<Instant>>>,
    messages: Mutex<MessageLimit>,
}

/// Counts texts, to stop a flood of them.
struct MessageLimit {
    since: Instant,
    count: usize,
}

impl MessageLimit {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            count: 0,
        }
    }

    /// Whether one more text is fine.
    fn allow(&mut self) -> bool {
        if self.since.elapsed() >= Duration::from_secs(60) {
            *self = Self::new();
        }
        self.count += 1;
        self.count <= MAX_MESSAGES_PER_MINUTE
    }
}

struct WaitingOffer {
    peer: Peer,
    files: HashMap<String, FileDto>,
    total_bytes: u64,
    decision: oneshot::Sender<PrepareUploadDecisionV2>,
}

struct Session {
    peer: Peer,
    tracker: Tracker,
    cancel: CancellationToken,
    files_in_progress: usize,
    ended: Option<SessionEndReasonV2>,
    stalled: bool,
}

impl Receiving {
    pub(crate) fn new(
        identity: Identity,
        store: FileStore,
        trusted: Arc<TrustStore>,
        events: mpsc::UnboundedSender<Event>,
    ) -> Self {
        Self {
            identity,
            store,
            trusted,
            events,
            offers: Mutex::default(),
            sessions: Arc::default(),
            last_answer: Arc::default(),
            messages: Mutex::new(MessageLimit::new()),
        }
    }

    /// Asks the user about files that another device wants to send.
    pub(crate) fn offer(
        &self,
        id: String,
        peer: Peer,
        files: HashMap<String, FileDto>,
        decision: oneshot::Sender<PrepareUploadDecisionV2>,
    ) {
        // If sending the decision fails, the sender is already gone.
        let trust = self
            .trusted
            .check(&peer.sender.name, peer.sender.id.as_deref());
        if let Some(text) = message(&files) {
            // Nobody has to accept a text, so a hostile device could send thousands of them.
            if !self.messages.lock().allow() {
                let _ = decision.send(PrepareUploadDecisionV2::Decline);
                return;
            }
            let _ = decision.send(PrepareUploadDecisionV2::Accept(Default::default()));
            answered(&self.last_answer);
            self.emit(Event::Message {
                sender: peer.sender,
                trust,
                text: text.to_owned(),
            });
            return;
        }

        let total_bytes = files
            .values()
            .fold(0_u64, |total, file| total.saturating_add(file.size));
        if let Err(error) = self.check(&files, total_bytes) {
            let _ = decision.send(PrepareUploadDecisionV2::Decline);
            answered(&self.last_answer);
            let mut transfer = new_transfer(id, &peer, files.len(), total_bytes);
            transfer.state = TransferState::Failed;
            transfer.error = Some(error);
            self.emit(Event::Transfer { transfer });
            return;
        }

        let mut names: Vec<OfferedFile> = files
            .values()
            .map(|file| OfferedFile {
                name: safe_path(&file.file_name).to_string_lossy().into_owned(),
                size: file.size,
            })
            .collect();
        names.sort_by(|first, second| first.name.cmp(&second.name));
        let offer = Offer {
            id: id.clone(),
            sender: peer.sender.clone(),
            trust,
            files: names,
            total_bytes,
        };

        self.offers.lock().insert(
            id.clone(),
            WaitingOffer {
                peer,
                files,
                total_bytes,
                decision,
            },
        );
        if trust == Trust::Trusted {
            self.answer(&id, true);
        } else {
            self.emit(Event::Offer { offer });
        }
    }

    /// Accepts or refuses an offer. Returns `false` if it is no longer valid.
    pub(crate) fn answer(&self, id: &str, accept: bool) -> bool {
        let Some(offer) = self.offers.lock().remove(id) else {
            return false;
        };
        if !accept {
            answered(&self.last_answer);
            return offer
                .decision
                .send(PrepareUploadDecisionV2::Decline)
                .is_ok();
        }
        if offer.decision.is_closed() {
            self.emit(Event::OfferWithdrawn { id: id.to_owned() });
            return false;
        }

        // The first file can arrive right after the answer, so the session must exist before it.
        let transfer = new_transfer(
            id.to_owned(),
            &offer.peer,
            offer.files.len(),
            offer.total_bytes,
        );
        let session = Session {
            peer: offer.peer,
            tracker: Tracker::new(transfer, self.events.clone()),
            cancel: CancellationToken::new(),
            files_in_progress: 0,
            ended: None,
            stalled: false,
        };
        self.sessions.lock().insert(id.to_owned(), session);
        let accepted = PrepareUploadDecisionV2::Accept(offer.files.into_keys().collect());
        if offer.decision.send(accepted).is_err() {
            self.end(id, SessionEndReasonV2::Cancelled);
            return false;
        }
        true
    }

    /// The sender took back its offer.
    pub(crate) fn withdraw(&self, id: &str) {
        if self.offers.lock().remove(id).is_some() {
            self.emit(Event::OfferWithdrawn { id: id.to_owned() });
        }
    }

    /// Saves one file of an accepted offer.
    pub(crate) fn save(&self, id: &str, file: FileDto, target: oneshot::Sender<FileUploadTarget>) {
        let cancel = {
            let mut sessions = self.sessions.lock();
            // Without a target, the server answers with an error.
            let Some(session) = sessions.get_mut(id) else {
                return;
            };
            session.files_in_progress += 1;
            session.cancel.clone()
        };

        let sessions = Arc::clone(&self.sessions);
        let last_answer = Arc::clone(&self.last_answer);
        let store = self.store.clone();
        let id = id.to_owned();
        tokio::spawn(async move {
            let result = receive_file(&store, &file, target, &cancel, |count| {
                if let Some(session) = sessions.lock().get_mut(&id) {
                    session.tracker.add_bytes(count);
                }
            })
            .await;
            answered(&last_answer);

            let mut sessions = sessions.lock();
            if let Some(session) = sessions.get_mut(&id) {
                session.files_in_progress -= 1;
                match result {
                    Ok(path) => session.tracker.file_done(Some(path)),
                    Err(error) => session.tracker.file_failed(error),
                }
            }
            finish_if_complete(&mut sessions, &id);
        });
    }

    /// The server closed the session.
    pub(crate) fn end(&self, id: &str, reason: SessionEndReasonV2) {
        let mut sessions = self.sessions.lock();
        if let Some(session) = sessions.get_mut(id) {
            session.ended = Some(reason);
            if reason == SessionEndReasonV2::Cancelled {
                session.cancel.cancel();
            }
        }
        finish_if_complete(&mut sessions, id);
    }

    /// Stops receiving and tells the sender. Returns `false` if there is no such transfer.
    pub(crate) async fn cancel(&self, id: &str, server: &ServerHandle) -> bool {
        let sender = {
            let sessions = self.sessions.lock();
            let Some(session) = sessions.get(id) else {
                return false;
            };
            let peer = &session.peer;
            (peer.sender.clone(), peer.port, peer.protocol)
        };

        // Tell the sender before the connection is cut. Otherwise it reports a failure instead of a
        // cancelled transfer.
        server.cancel_v2_session(id).await;
        self.tell_sender(id, sender).await;
        self.end(id, SessionEndReasonV2::Cancelled);
        true
    }

    /// Stops everything, so that no partial files stay on the disk.
    pub(crate) async fn cancel_all(&self, server: &ServerHandle) {
        let offers: Vec<String> = self.offers.lock().keys().cloned().collect();
        for id in offers {
            self.answer(&id, false);
        }

        let running: Vec<String> = self.sessions.lock().keys().cloned().collect();
        for id in &running {
            self.cancel(id, server).await;
        }
        // A session is removed when the last of its files was cleaned up.
        while !self.sessions.lock().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Ends transfers whose sender is gone, so that others can send again.
    pub(crate) async fn stop_stalled(&self, server: &ServerHandle) {
        let stalled: Vec<String> = {
            let mut sessions = self.sessions.lock();
            sessions
                .iter_mut()
                .filter(|(_, session)| session.tracker.idle() > STALLED_AFTER)
                .map(|(id, session)| {
                    session.stalled = true;
                    session.tracker.file_failed(Problem::silent());
                    id.clone()
                })
                .collect()
        };
        for id in stalled {
            self.cancel(&id, server).await;
        }
    }

    /// Waits until the last answers had time to reach their senders. The server cuts all connections
    /// when it stops.
    pub(crate) async fn wait_for_answers(&self) {
        let last_answer = *self.last_answer.lock();
        if let Some(last_answer) = last_answer {
            tokio::time::sleep_until((last_answer + ANSWER_TIME).into()).await;
        }
    }

    fn check(&self, files: &HashMap<String, FileDto>, total_bytes: u64) -> Result<(), Problem> {
        if files.len() > MAX_FILES {
            let message = format!("more than {MAX_FILES} files were offered at once");
            return Err(Problem::new(ProblemKind::TooManyFiles, MAX_FILES, message));
        }
        self.store
            .check_space(total_bytes)
            .map_err(|error| Problem::from(&error))
    }

    /// Tells the sender that its transfer was cancelled, but keeps the offer.
    #[cfg(test)]
    pub(crate) async fn cancel_early(&self, id: &str) {
        let sender = {
            let offers = self.offers.lock();
            let peer = &offers[id].peer;
            (peer.sender.clone(), peer.port, peer.protocol)
        };
        self.tell_sender(id, sender).await;
    }

    async fn tell_sender(&self, id: &str, (sender, port, protocol): (Sender, u16, ProtocolType)) {
        let client = LsHttpClientV2::try_new(
            self.identity.private_key_pem(),
            self.identity.certificate_pem(),
            sender.id,
            Some(CANCEL_TIMEOUT),
        );
        let result = match client {
            Ok(client) => client.cancel(protocol, &sender.address, port, id).await,
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            tracing::debug!("the sender was not told about the cancelled transfer: {error}");
        }
    }

    fn emit(&self, event: Event) {
        // Nobody listens any more when the app is closing.
        let _ = self.events.send(event);
    }
}

fn answered(last_answer: &Mutex<Option<Instant>>) {
    *last_answer.lock() = Some(Instant::now());
}

fn finish_if_complete(sessions: &mut HashMap<String, Session>, id: &str) {
    let complete = sessions
        .get(id)
        .is_some_and(|session| session.ended.is_some() && session.files_in_progress == 0);
    if !complete {
        return;
    }
    if let Some(mut session) = sessions.remove(id) {
        let transfer = session.tracker.transfer();
        let cancelled = session.ended == Some(SessionEndReasonV2::Cancelled);
        let state = if cancelled && !session.stalled {
            TransferState::Cancelled
        } else if transfer.files_done == transfer.files_total {
            TransferState::Done
        } else {
            TransferState::Failed
        };
        session.tracker.finish(state);
    }
}

fn new_transfer(id: String, peer: &Peer, files_total: usize, bytes_total: u64) -> Transfer {
    Transfer {
        id,
        direction: Direction::Receive,
        peer: peer.sender.name.clone(),
        state: TransferState::Running,
        is_text: false,
        files_total,
        files_done: 0,
        bytes_total,
        bytes_done: 0,
        bytes_per_second: 0,
        saved: Vec::new(),
        error: None,
    }
}

/// LocalSend sends a text as a single small text file that has its content in the preview.
fn message(files: &HashMap<String, FileDto>) -> Option<&str> {
    let mut files = files.values();
    let (Some(file), None) = (files.next(), files.next()) else {
        return None;
    };
    let is_text = file.file_type == "text" || file.file_type.starts_with("text/");
    file.preview
        .as_deref()
        .filter(|text| is_text && text.len() <= MAX_MESSAGE_BYTES)
}

async fn receive_file(
    store: &FileStore,
    file: &FileDto,
    target: oneshot::Sender<FileUploadTarget>,
    cancel: &CancellationToken,
    on_bytes: impl Fn(u64),
) -> Result<PathBuf, Problem> {
    let (chunk_sender, chunks) = mpsc::channel(CHUNKS_IN_MEMORY);
    let (result_sender, result_rx) = oneshot::channel();
    let accepted = target.send(FileUploadTarget::Stream {
        binary_tx: chunk_sender,
        result_rx,
    });
    if accepted.is_err() {
        let message = "the sender disconnected";
        return Err(Problem::new(ProblemKind::Incomplete, "", message));
    }

    let result = tokio::select! {
        () = cancel.cancelled() => {
            let message = "the transfer was cancelled";
            Err(Problem::new(ProblemKind::Cancelled, "", message))
        }
        result = write(store, file, chunks, on_bytes) => {
            result.map_err(|error| Problem::from(&error))
        }
    };
    // The sender does not need to know the reason, which can contain the name of a folder. It does
    // not matter if the sender is gone.
    let answer = result.as_ref().map(|_| ());
    let _ = result_sender.send(answer.map_err(|_| "the file was not saved".to_owned()));
    result
}

async fn write(
    store: &FileStore,
    file: &FileDto,
    mut chunks: mpsc::Receiver<Bytes>,
    on_bytes: impl Fn(u64),
) -> Result<PathBuf, IncomingError> {
    let info = FileInfo {
        name: file.file_name.clone(),
        size: file.size,
        sha256: file.sha256.clone(),
        modified: file
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.modified_time()),
    };
    let mut output = IncomingFile::create(store, info).await?;
    while let Some(chunk) = chunks.recv().await {
        output.write(&chunk).await?;
        on_bytes(chunk.len() as u64);
    }
    output.finish().await
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use ferrydrop_core::DeviceKind;
    use localsend::{
        http::{client::ClientError, dto_v2::PrepareUploadRequestDtoV2},
        reqwest::Body,
    };

    use super::*;
    use crate::{Node, NodeConfig};

    struct Setup {
        node: Node,
        events: mpsc::UnboundedReceiver<Event>,
        client: LsHttpClientV2,
        fingerprint: String,
        dir: tempfile::TempDir,
    }

    impl Setup {
        async fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let (sender, events) = mpsc::unbounded_channel();
            let node = Node::start(
                NodeConfig {
                    identity: Identity::load_or_create(&dir.path().join("receiver")).unwrap(),
                    name: "Desk".to_owned(),
                    kind: DeviceKind::Computer,
                    port: 0,
                    store: FileStore::new(dir.path().join("inbox")),
                    trusted: Arc::new(TrustStore::load(dir.path()).unwrap()),
                },
                sender,
            )
            .await
            .unwrap();
            let identity = Identity::load_or_create(&dir.path().join("sender")).unwrap();
            let client = LsHttpClientV2::try_new(
                identity.private_key_pem(),
                identity.certificate_pem(),
                None,
                None,
            )
            .unwrap();
            Self {
                node,
                events,
                client,
                fingerprint: identity.fingerprint().to_owned(),
                dir,
            }
        }

        fn inbox(&self) -> PathBuf {
            self.dir.path().join("inbox")
        }

        async fn next(&mut self) -> Event {
            loop {
                let event = tokio::time::timeout(Duration::from_secs(10), self.events.recv());
                match event.await.unwrap().unwrap() {
                    Event::Devices { .. } => {}
                    event => return event,
                }
            }
        }

        async fn finished(&mut self) -> Transfer {
            loop {
                if let Event::Transfer { transfer } = self.next().await
                    && transfer.state.is_final()
                {
                    return transfer;
                }
            }
        }

        /// Offers files, answers the offer, and returns the session and the token of each file.
        async fn offer(
            &mut self,
            files: Vec<FileDto>,
            accept: bool,
        ) -> Result<(String, HashMap<String, String>), ClientError> {
            let Self {
                node,
                events,
                client,
                fingerprint,
                ..
            } = self;
            let request = PrepareUploadRequestDtoV2 {
                info: RegisterDtoV2 {
                    alias: "Phone".to_owned(),
                    version: "2.2".to_owned(),
                    device_model: None,
                    device_type: None,
                    fingerprint: fingerprint.clone(),
                    port: 9,
                    protocol: ProtocolType::Https,
                    download: false,
                },
                files: files
                    .into_iter()
                    .map(|file| (file.id.clone(), file))
                    .collect(),
            };
            let port = node.port();
            let prepare = client.prepare_upload(
                ProtocolType::Https,
                "127.0.0.1",
                port,
                None,
                request,
                None,
                CancellationToken::new(),
            );
            let answer = async {
                loop {
                    let event = tokio::time::timeout(Duration::from_secs(10), events.recv());
                    if let Event::Offer { offer } = event.await.unwrap().unwrap() {
                        assert!(node.answer(&offer.id, accept));
                        return offer;
                    }
                }
            };
            let (response, offer) = tokio::join!(prepare, answer);
            assert_eq!(offer.sender.name, "Phone");
            assert_eq!(offer.sender.id.as_ref(), Some(&*fingerprint));
            let response = response?.response.unwrap();
            Ok((response.session_id, response.files))
        }

        async fn upload(
            &self,
            session: &str,
            file: &str,
            token: &str,
            content: &'static str,
        ) -> Result<(), ClientError> {
            self.client
                .upload(
                    ProtocolType::Https,
                    "127.0.0.1",
                    self.node.port(),
                    None,
                    session,
                    file,
                    token,
                    Body::from(content),
                    CancellationToken::new(),
                )
                .await
        }
    }

    fn file(id: &str, name: &str, size: u64) -> FileDto {
        FileDto {
            id: id.to_owned(),
            file_name: name.to_owned(),
            size,
            file_type: "application/octet-stream".to_owned(),
            sha256: None,
            preview: None,
            metadata: None,
        }
    }

    fn files_in(path: &Path) -> usize {
        fs::read_dir(path).map(Iterator::count).unwrap_or_default()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn saves_accepted_files() {
        let mut setup = Setup::new().await;

        let (session, tokens) = setup
            .offer(vec![file("a", "a.txt", 5), file("b", "../b.txt", 3)], true)
            .await
            .unwrap();
        setup
            .upload(&session, "a", &tokens["a"], "hello")
            .await
            .unwrap();
        setup
            .upload(&session, "b", &tokens["b"], "bye")
            .await
            .unwrap();
        let transfer = setup.finished().await;

        assert_eq!(transfer.state, TransferState::Done);
        assert_eq!((transfer.files_done, transfer.bytes_done), (2, 8));
        assert_eq!(
            fs::read_to_string(setup.inbox().join("a.txt")).unwrap(),
            "hello"
        );
        assert_eq!(
            fs::read_to_string(setup.inbox().join("b.txt")).unwrap(),
            "bye"
        );
        setup.node.stop().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn saves_nothing_when_refused() {
        let mut setup = Setup::new().await;

        let result = setup.offer(vec![file("a", "a.txt", 5)], false).await;

        assert!(matches!(result, Err(ClientError::StatusCode(error)) if error.status == 403));
        assert_eq!(files_in(&setup.inbox()), 0);
        setup.node.stop().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn refuses_wrong_tokens_and_sizes() {
        let mut setup = Setup::new().await;
        let (session, tokens) = setup
            .offer(vec![file("a", "a.txt", 5), file("b", "b.txt", 5)], true)
            .await
            .unwrap();

        let wrong_token = setup.upload(&session, "a", "guess", "hello").await;
        let too_long = setup
            .upload(&session, "a", &tokens["a"], "hello world")
            .await;
        let too_short = setup.upload(&session, "b", &tokens["b"], "hi").await;
        let transfer = setup.finished().await;

        assert!(matches!(wrong_token, Err(ClientError::StatusCode(error)) if error.status == 403));
        assert!(too_long.is_err());
        assert!(too_short.is_err());
        assert_eq!(transfer.state, TransferState::Failed);
        let kind = transfer.error.unwrap().kind;
        assert!(matches!(
            kind,
            ProblemKind::TooLong | ProblemKind::Incomplete
        ));
        assert_eq!(files_in(&setup.inbox()), 0);
        setup.node.stop().await;
    }

    #[test]
    fn stops_a_flood_of_texts() {
        let mut limit = MessageLimit::new();
        let allowed = (0..1000).filter(|_| limit.allow()).count();
        assert_eq!(allowed, MAX_MESSAGES_PER_MINUTE);

        limit.since -= Duration::from_secs(60);
        assert!(limit.allow());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn refuses_a_damaged_file() {
        let mut setup = Setup::new().await;
        let mut damaged = file("a", "a.txt", 5);
        damaged.sha256 = Some("0".repeat(64));

        let (session, tokens) = setup.offer(vec![damaged], true).await.unwrap();
        let result = setup.upload(&session, "a", &tokens["a"], "hello").await;

        assert!(result.is_err());
        assert_eq!(setup.finished().await.state, TransferState::Failed);
        assert_eq!(files_in(&setup.inbox()), 0);
        setup.node.stop().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cancelling_removes_partial_files_and_frees_the_device() {
        let mut setup = Setup::new().await;
        let (session, _) = setup
            .offer(vec![file("a", "a.txt", 5)], true)
            .await
            .unwrap();

        assert!(setup.node.cancel(&session).await);

        assert_eq!(setup.finished().await.state, TransferState::Cancelled);
        assert_eq!(files_in(&setup.inbox()), 0);
        assert!(!setup.node.cancel(&session).await);
        setup
            .offer(vec![file("b", "b.txt", 5)], true)
            .await
            .unwrap();
        setup.node.stop().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn going_offline_cancels_everything() {
        let mut setup = Setup::new().await;
        let offered = vec![file("a", "a.txt", 5)];
        setup.offer(offered, true).await.unwrap();

        setup.node.stop().await;

        loop {
            if let Event::Transfer { transfer } = setup.events.recv().await.unwrap()
                && transfer.state.is_final()
            {
                assert_eq!(transfer.state, TransferState::Cancelled);
                break;
            }
        }
        assert_eq!(files_in(&setup.dir.path().join("inbox")), 0);
    }

    #[test]
    fn only_a_single_small_text_is_a_message() {
        let mut text = file("a", "a.txt", 5);
        text.file_type = "text/plain".to_owned();
        text.preview = Some("hello".to_owned());
        let one = HashMap::from([("a".to_owned(), text.clone())]);
        let two = HashMap::from([
            ("a".to_owned(), text.clone()),
            ("b".to_owned(), file("b", "b.txt", 1)),
        ]);
        text.preview = Some("x".repeat(MAX_MESSAGE_BYTES + 1));
        let long = HashMap::from([("a".to_owned(), text)]);

        assert_eq!(message(&one), Some("hello"));
        assert_eq!(message(&two), None);
        assert_eq!(message(&long), None);
    }
}
