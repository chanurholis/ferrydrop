//! Answers the requests of browsers.

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use axum::{
    Form, Router,
    body::Body,
    extract::{ConnectInfo, Path, Request, State},
    http::{
        HeaderMap, HeaderName, HeaderValue, StatusCode,
        header::{
            CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_SECURITY_POLICY,
            CONTENT_TYPE, COOKIE, LOCATION, REFERRER_POLICY, SET_COOKIE, X_CONTENT_TYPE_OPTIONS,
        },
    },
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post, put},
};
use ferrydrop_core::{
    Direction, FileInfo, IncomingFile, Problem, ProblemKind, incoming::IncomingError,
};
use futures_util::StreamExt;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use tokio::{fs::File, io::AsyncReadExt};
use tokio_util::io::ReaderStream;

use crate::{
    listener::BrowserAddress, page, sharing::Share, texts::Texts, transfer::BrowserTransfer,
};

const COOKIE_NAME: &str = "ferrydrop";

/// When the uploaded file was last changed, in milliseconds since 1970.
const MODIFIED: HeaderName = HeaderName::from_static("x-modified");

/// The page only uses its own script and style, and cannot be shown inside another page.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; \
                      form-action 'self'; base-uri 'none'; frame-ancestors 'none'";

const READ_BUFFER: usize = 256 * 1024;

/// A browser that sends nothing for this long is gone.
const STALLED_AFTER: Duration = Duration::from_secs(60);

type App = State<Arc<Share>>;

/// The connection of the browser. It holds the address of the other device.
type Browser = ConnectInfo<BrowserAddress>;

pub(crate) fn routes(
    share: Arc<Share>,
) -> axum::extract::connect_info::IntoMakeServiceWithConnectInfo<Router, BrowserAddress> {
    let base = &share.base;
    let files = Router::new()
        .route(base, get(show_page))
        .route(&format!("{base}/files/{{index}}"), get(download))
        .route(&format!("{base}/upload/{{name}}"), put(upload))
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&share),
            require_pin,
        ));
    let open = Router::new()
        .route(&format!("{base}/pin"), post(enter_pin))
        .route(&format!("{base}/page.css"), get(style))
        .route(&format!("{base}/page.js"), get(script));

    files
        .merge(open)
        // This also runs for unknown links, so they look the same as a closed page.
        .layer(middleware::map_response(protect))
        .with_state(share)
        .into_make_service_with_connect_info()
}

async fn protect(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in [
        (CACHE_CONTROL, "no-store"),
        (CONTENT_SECURITY_POLICY, POLICY),
        (REFERRER_POLICY, "no-referrer"),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

async fn require_pin(
    State(share): App,
    headers: HeaderMap,
    request: Request,
    next: Next,
) -> Response {
    if share.pin.is_some() && !has_session(&headers, &share.session) {
        return ask_for_pin(&share, &headers, false);
    }
    share.touch();
    next.run(request).await
}

fn has_session(headers: &HeaderMap, session: &str) -> bool {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .any(|(name, value)| name == COOKIE_NAME && value == session)
}

fn ask_for_pin(share: &Share, headers: &HeaderMap, wrong: bool) -> Response {
    let page = page::pin(share, Texts::for_browser(headers), wrong);
    (StatusCode::UNAUTHORIZED, Html(page)).into_response()
}

#[derive(Deserialize)]
struct PinForm {
    pin: String,
}

async fn enter_pin(State(share): App, headers: HeaderMap, Form(form): Form<PinForm>) -> Response {
    if !share.check_pin(&form.pin) {
        return ask_for_pin(&share, &headers, true);
    }
    share.touch();
    let cookie = format!(
        "{COOKIE_NAME}={}; Path={}; HttpOnly; SameSite=Strict",
        share.session, share.base
    );
    (
        StatusCode::SEE_OTHER,
        [(SET_COOKIE, cookie), (LOCATION, share.base.clone())],
    )
        .into_response()
}

async fn show_page(State(share): App, headers: HeaderMap) -> Html<String> {
    Html(page::files(&share, Texts::for_browser(&headers)))
}

async fn style() -> impl IntoResponse {
    (
        [(CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../assets/page.css"),
    )
}

async fn script() -> impl IntoResponse {
    (
        [(CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../assets/page.js"),
    )
}

async fn download(
    State(share): App,
    ConnectInfo(browser): Browser,
    Path(index): Path<usize>,
    headers: HeaderMap,
) -> Response {
    let texts = Texts::for_browser(&headers);
    let Some(file) = share.files.get(index) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(permit) = Arc::clone(&share.transfers).try_acquire_owned() else {
        return busy(texts);
    };
    let opened = async {
        let input = File::open(&file.path).await?;
        // The size can be different from when sharing started.
        let size = input.metadata().await?.len();
        std::io::Result::Ok((input, size))
    };
    let (input, size) = match opened.await {
        Ok(opened) => opened,
        Err(error) => {
            tracing::warn!("a shared file cannot be read: {error}");
            return (StatusCode::NOT_FOUND, texts.file_is_gone).into_response();
        }
    };

    let mut transfer = BrowserTransfer::new(&share, permit, Direction::Send, browser.0, size);
    if size == 0 {
        transfer.done(None);
    }
    let content = ReaderStream::with_capacity(input.take(size), READ_BUFFER)
        .inspect(move |chunk| match chunk {
            Ok(chunk) => transfer.add_bytes(chunk.len()),
            Err(error) => {
                let message = format!("cannot read the file: {error}");
                transfer.failed(Problem::new(ProblemKind::CannotRead, error, message));
            }
        })
        .take_until(share.closed.clone().cancelled_owned());

    // Browsers save every file in the same folder.
    let name = file.name.rsplit('/').next().unwrap_or_default();
    let name = utf8_percent_encode(name, NON_ALPHANUMERIC);
    let headers = [
        (CONTENT_LENGTH, size.to_string()),
        (
            CONTENT_TYPE,
            mime_guess::from_path(&file.path)
                .first_or_octet_stream()
                .to_string(),
        ),
        (
            CONTENT_DISPOSITION,
            format!("attachment; filename*=UTF-8''{name}"),
        ),
    ];
    (headers, Body::from_stream(content)).into_response()
}

async fn upload(
    State(share): App,
    ConnectInfo(browser): Browser,
    Path(name): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let texts = Texts::for_browser(&headers);
    let Some(size) = number(&headers, &CONTENT_LENGTH) else {
        return StatusCode::LENGTH_REQUIRED.into_response();
    };
    let Ok(permit) = Arc::clone(&share.transfers).try_acquire_owned() else {
        return busy(texts);
    };
    let mut transfer = BrowserTransfer::new(&share, permit, Direction::Receive, browser.0, size);
    if let Err(error) = transfer.reserve_space(size) {
        transfer.failed(Problem::from(&error));
        return (StatusCode::INSUFFICIENT_STORAGE, texts.disk_full).into_response();
    }

    // The page only sends single files. Without this check, others could choose a folder.
    let name = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned();
    let info = FileInfo {
        name,
        size,
        sha256: None,
        modified: number(&headers, &MODIFIED)
            .and_then(|time| SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(time))),
    };
    let saved = async {
        let mut output = IncomingFile::create(&share.store, info).await?;
        let mut content = body.into_data_stream();
        while let Some(chunk) = tokio::time::timeout(STALLED_AFTER, content.next())
            .await
            .map_err(|_| IncomingError::TooShort)?
        {
            let chunk = chunk.map_err(|_| IncomingError::TooShort)?;
            output.write(&chunk).await?;
            transfer.add_bytes(chunk.len());
        }
        output.finish().await
    };
    let result = tokio::select! {
        () = share.closed.cancelled() => return StatusCode::GONE.into_response(),
        result = saved => result,
    };
    match result {
        Ok(path) => {
            transfer.done(Some(path));
            share.touch();
            StatusCode::CREATED.into_response()
        }
        Err(error) => {
            transfer.failed(Problem::from(&error));
            (StatusCode::INTERNAL_SERVER_ERROR, texts.not_saved).into_response()
        }
    }
}

fn number(headers: &HeaderMap, name: &HeaderName) -> Option<u64> {
    headers.get(name)?.to_str().ok()?.parse().ok()
}

fn busy(texts: &Texts) -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, texts.busy).into_response()
}
