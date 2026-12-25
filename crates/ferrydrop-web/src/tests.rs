//! Uses the page like a browser.

use std::{fs, net::Ipv4Addr, path::PathBuf, time::Duration};

use ferrydrop_core::{Direction, Event, FileStore, SharingEnd, Transfer, TransferState};
use reqwest::{
    Body, Client, StatusCode,
    header::{ACCEPT_LANGUAGE, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, COOKIE, SET_COOKIE},
    redirect::Policy,
};
use tokio::{sync::mpsc, task::JoinHandle};

use crate::{Sharing, SharingConfig, SharingError, sharing::UNUSED_AFTER};

/// The client needs this, even though the page is not encrypted.
#[allow(deprecated, reason = "nothing is encrypted with it")]
fn install_provider() {
    // This fails if another test was faster.
    let _ = rustls::crypto::ring::default_provider().install_default();
}

struct Setup {
    sharing: Sharing,
    events: mpsc::UnboundedReceiver<Event>,
    browser: Client,
    dir: tempfile::TempDir,
}

impl Setup {
    async fn new(files: &[(&str, &str)], pin: Option<&str>, unused_after: Duration) -> Self {
        install_provider();
        let dir = tempfile::tempdir().unwrap();
        let files = files
            .iter()
            .map(|(name, content)| {
                let path = dir.path().join(name);
                fs::write(&path, content).unwrap();
                path
            })
            .collect();
        let (sender, events) = mpsc::unbounded_channel();
        let config = SharingConfig {
            name: "Desk <1>".to_owned(),
            files,
            store: FileStore::new(dir.path().join("inbox")),
            pin: pin.map(str::to_owned),
            port: 0,
        };
        let sharing = Sharing::start_at(config, sender, &[Ipv4Addr::LOCALHOST], unused_after)
            .await
            .unwrap();
        Self {
            sharing,
            events,
            browser: Client::builder().redirect(Policy::none()).build().unwrap(),
            dir,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.sharing.links()[0].url)
    }

    fn inbox(&self, name: &str) -> PathBuf {
        self.dir.path().join("inbox").join(name)
    }

    /// Starts an upload that announces more than it sends, so it would never end.
    fn endless_upload(
        &self,
        name: &str,
        size: u64,
    ) -> JoinHandle<reqwest::Result<reqwest::Response>> {
        let content = futures_util::StreamExt::chain(
            futures_util::stream::iter([std::io::Result::Ok("hello")]),
            futures_util::stream::pending(),
        );
        let request = self
            .browser
            .put(self.url(&format!("/upload/{name}")))
            .header("content-length", size)
            .body(Body::wrap_stream(content));
        tokio::spawn(request.send())
    }

    async fn status(&self, url: &str) -> StatusCode {
        self.browser.get(url).send().await.unwrap().status()
    }

    async fn enter_pin(&self, pin: &str) -> reqwest::Response {
        let request = self
            .browser
            .post(self.url("/pin"))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(format!("pin={pin}"));
        request.send().await.unwrap()
    }

    async fn next(&mut self) -> Event {
        let event = tokio::time::timeout(Duration::from_secs(10), self.events.recv());
        event.await.unwrap().unwrap()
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

    async fn ended(&mut self) -> SharingEnd {
        loop {
            if let Event::SharingEnded { reason } = self.next().await {
                return reason;
            }
        }
    }
}

#[tokio::test]
async fn a_browser_can_download_shared_files() {
    let mut setup = Setup::new(&[("résumé & co.pdf", "hello")], None, UNUSED_AFTER).await;

    let page = setup.browser.get(setup.url("")).send().await.unwrap();
    assert!(page.headers().contains_key(CONTENT_SECURITY_POLICY));
    let page = page.text().await.unwrap();
    let file = setup
        .browser
        .get(setup.url("/files/0"))
        .send()
        .await
        .unwrap();
    let name = file.headers()[CONTENT_DISPOSITION]
        .to_str()
        .unwrap()
        .to_owned();
    let content = file.text().await.unwrap();
    let request = setup.browser.get(setup.url(""));
    let translated = request.header(ACCEPT_LANGUAGE, "id-ID,id;q=0.9");
    let translated = translated.send().await.unwrap().text().await.unwrap();

    assert!(page.contains(r#"<html lang="en">"#));
    assert!(translated.contains(r#"<html lang="id">"#));
    assert!(translated.contains("Kirim ke Desk"));
    assert!(page.contains("résumé &amp; co.pdf"));
    assert!(page.contains("Desk &lt;1&gt;"));
    assert_eq!(
        name,
        "attachment; filename*=UTF-8''r%C3%A9sum%C3%A9%20%26%20co%2Epdf"
    );
    assert_eq!(content, "hello");
    let transfer = setup.finished().await;
    assert_eq!(transfer.direction, Direction::Send);
    assert_eq!(
        (transfer.state, transfer.bytes_done),
        (TransferState::Done, 5)
    );
    assert_eq!(
        setup.status(&setup.url("/files/1")).await,
        StatusCode::NOT_FOUND
    );
    setup.sharing.stop().await;
}

#[tokio::test]
async fn a_browser_can_upload_files() {
    let mut setup = Setup::new(&[], None, UNUSED_AFTER).await;

    for content in ["first", "second"] {
        let request = setup
            .browser
            .put(setup.url("/upload/..%2FIMG%200001.jpg"))
            .header("x-modified", "1000000000000")
            .body(content);
        assert_eq!(request.send().await.unwrap().status(), StatusCode::CREATED);
    }

    let transfer = setup.finished().await;
    assert_eq!(transfer.direction, Direction::Receive);
    assert_eq!(transfer.saved, [setup.inbox("IMG 0001.jpg")]);
    assert_eq!(
        fs::read_to_string(setup.inbox("IMG 0001.jpg")).unwrap(),
        "first"
    );
    assert_eq!(
        fs::read_to_string(setup.inbox("IMG 0001 (1).jpg")).unwrap(),
        "second"
    );
    setup.sharing.stop().await;
}

#[tokio::test]
async fn an_upload_without_a_size_is_refused() {
    let setup = Setup::new(&[], None, UNUSED_AFTER).await;
    let content = futures_util::stream::iter([std::io::Result::Ok("hello")]);

    let request = setup
        .browser
        .put(setup.url("/upload/a.txt"))
        .body(Body::wrap_stream(content));

    let status = request.send().await.unwrap().status();
    assert_eq!(status, StatusCode::LENGTH_REQUIRED);
    setup.sharing.stop().await;
}

#[tokio::test]
async fn nothing_works_without_the_right_link() {
    let setup = Setup::new(&[("a.txt", "hello")], None, UNUSED_AFTER).await;
    let url = setup.url("");
    let (server, _) = url.rsplit_once('/').unwrap();

    for path in [
        "",
        "/",
        "/files/0",
        "/00000000000000000000000000000000/files/0",
    ] {
        let status = setup.status(&format!("{server}{path}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    setup.sharing.stop().await;
}

#[tokio::test]
async fn the_pin_protects_the_page_and_the_files() {
    let setup = Setup::new(&[("a.txt", "hello")], Some("4711"), UNUSED_AFTER).await;
    let file = setup.url("/files/0");

    assert_eq!(setup.status(&setup.url("")).await, StatusCode::UNAUTHORIZED);
    assert_eq!(setup.status(&file).await, StatusCode::UNAUTHORIZED);
    let upload = setup.browser.put(setup.url("/upload/a.txt")).body("x");
    assert_eq!(
        upload.send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        setup.enter_pin("1").await.status(),
        StatusCode::UNAUTHORIZED
    );

    let answer = setup.enter_pin("4711").await;
    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    let cookie = answer.headers()[SET_COOKIE].to_str().unwrap();
    let (cookie, _) = cookie.split_once(';').unwrap();
    let request = setup.browser.get(&file).header(COOKIE, cookie);
    assert_eq!(request.send().await.unwrap().text().await.unwrap(), "hello");
    setup.sharing.stop().await;
}

#[tokio::test]
async fn too_many_wrong_pins_close_the_page() {
    let mut setup = Setup::new(&[], Some("4711"), UNUSED_AFTER).await;

    for _ in 0..5 {
        assert_eq!(
            setup.enter_pin("1").await.status(),
            StatusCode::UNAUTHORIZED
        );
    }

    assert_eq!(setup.ended().await, SharingEnd::WrongPin);
    assert!(setup.sharing.is_closed());
}

#[tokio::test]
async fn the_page_closes_when_nobody_uses_it() {
    let mut setup = Setup::new(&[], None, Duration::from_millis(300)).await;

    assert_eq!(setup.ended().await, SharingEnd::Unused);
    assert!(setup.browser.get(setup.url("")).send().await.is_err());
}

#[tokio::test]
async fn stopping_cuts_a_running_upload() {
    let mut setup = Setup::new(&[], None, UNUSED_AFTER).await;
    let upload = setup.endless_upload("a.txt", 1000);
    while !matches!(setup.next().await, Event::Transfer { .. }) {}

    let url = setup.url("");
    let stop = tokio::time::timeout(Duration::from_secs(5), setup.sharing.stop());
    stop.await.unwrap();

    upload.abort();
    assert_eq!(
        fs::read_dir(setup.dir.path().join("inbox"))
            .unwrap()
            .count(),
        0
    );
    assert!(setup.browser.get(url).send().await.is_err());
}

#[tokio::test]
async fn an_upload_that_sends_nothing_does_not_keep_the_page_open() {
    let mut setup = Setup::new(&[], None, Duration::from_millis(500)).await;
    let upload = setup.endless_upload("a.txt", 1000);
    while !matches!(setup.next().await, Event::Transfer { .. }) {}

    assert_eq!(setup.ended().await, SharingEnd::Unused);
    upload.abort();
}

#[tokio::test]
async fn uploads_at_the_same_time_share_the_free_space() {
    let mut setup = Setup::new(&[], None, UNUSED_AFTER).await;
    let store = FileStore::new(setup.dir.path());
    // This fits once, but not twice.
    let size = (0..63)
        .rev()
        .map(|power| 1_u64 << power)
        .find(|size| store.check_space(*size).is_ok())
        .unwrap();

    let first = setup.endless_upload("a.txt", size);
    while !matches!(setup.next().await, Event::Transfer { .. }) {}
    let second = setup.endless_upload("b.txt", size).await.unwrap().unwrap();

    assert_eq!(second.status(), StatusCode::INSUFFICIENT_STORAGE);
    first.abort();
    setup.sharing.stop().await;
}

#[tokio::test]
async fn an_upload_cannot_choose_a_folder() {
    let setup = Setup::new(&[], None, UNUSED_AFTER).await;
    let url = setup.url("/upload/.config%2Fautostart%2F.a.desktop");

    let answer = setup.browser.put(url).body("hello").send().await.unwrap();

    assert_eq!(answer.status(), StatusCode::CREATED);
    assert_eq!(
        fs::read_to_string(setup.inbox("_a.desktop")).unwrap(),
        "hello"
    );
    setup.sharing.stop().await;
}

#[tokio::test]
async fn explains_which_file_cannot_be_shared() {
    let (sender, _events) = mpsc::unbounded_channel();
    let config = SharingConfig {
        name: "Desk".to_owned(),
        files: vec![PathBuf::from("missing.txt")],
        store: FileStore::new("inbox"),
        pin: None,
        port: 0,
    };

    let result = Sharing::start_at(config, sender, &[Ipv4Addr::LOCALHOST], UNUSED_AFTER).await;

    assert!(matches!(result, Err(SharingError::Unreadable(_))));
}

#[tokio::test]
async fn every_link_has_a_qr_code() {
    let setup = Setup::new(&[], None, UNUSED_AFTER).await;

    let link = &setup.sharing.links()[0];

    assert!(link.url.starts_with("http://127.0.0.1:"));
    assert!(link.qr_code.contains("<svg"));
    setup.sharing.stop().await;
}
