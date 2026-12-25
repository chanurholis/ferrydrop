//! Tells the user what happens while the window is closed or in the background.

use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use ferrydrop_core::{Direction, Event, Transfer, TransferState, Trust, text::clean_text};
use notify_rust::{Notification, Timeout};
use tauri::{AppHandle, Manager};

#[cfg(target_os = "linux")]
use crate::service::{Service, ServiceError};
use crate::texts::{count_files, explain, text};

const MAX_BODY_CHARACTERS: usize = 200;

/// Each notification uses a thread until it is closed.
const MAX_OPEN: usize = 20;

static OPEN: AtomicUsize = AtomicUsize::new(0);

/// The offers that are shown as notifications, with the numbers of the notifications.
/// Only Linux needs them.
#[derive(Default)]
#[cfg_attr(not(target_os = "linux"), expect(dead_code))]
pub struct ShownOffers(Mutex<HashMap<String, u32>>);

/// Tells macOS which app the notifications belong to. It only knows installed apps.
pub fn prepare(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if !tauri::is_dev()
        && let Err(error) = notify_rust::set_application(&app.config().identifier)
    {
        tracing::warn!("notifications belong to another app: {error}");
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Shows a notification for events that matter, unless the user is looking at the window.
pub fn notify(app: &AppHandle, event: &Event) {
    match event {
        Event::OfferWithdrawn { id } => dismiss(app, id, &text("offer.gone", &[])),
        Event::Offer { offer } if !is_visible(app) => {
            let files = count_files(offer.files.len());
            let title = text(
                "offer.title",
                &[("name", &offer.sender.name), ("files", &files)],
            );
            let mut lines: Vec<&str> = offer.files.iter().map(|file| file.name.as_str()).collect();
            let warning = text("offer.changed", &[("name", &offer.sender.name)]);
            if offer.trust == Trust::Changed {
                lines.insert(0, &warning);
            }
            show(app, &title, &lines.join("\n"), Some(offer.id.clone()));
        }
        Event::Message {
            sender,
            trust,
            text: body,
        } if !is_visible(app) => {
            let title = text("messageFrom", &[("name", &sender.name)]);
            let warning = text("offer.changed", &[("name", &sender.name)]);
            if *trust == Trust::Changed {
                show(app, &title, &format!("{warning}\n{body}"), None);
            } else {
                show(app, &title, body, None);
            }
        }
        Event::Transfer { transfer } => {
            if let Some(state) = result(transfer).filter(|_| !is_visible(app)) {
                let values = [
                    ("content", count_files(transfer.files_total)),
                    ("name", transfer.peer.clone()),
                ];
                let values = values.each_ref().map(|(key, value)| (*key, value.as_str()));
                show(app, &text("transfer.receive", &values), &state, None);
            }
        }
        _ => {}
    }
}

/// How receiving ended. The user started everything else, and knows about it.
fn result(transfer: &Transfer) -> Option<String> {
    if transfer.direction != Direction::Receive {
        return None;
    }
    match transfer.state {
        TransferState::Done => Some(text("state.done.receive", &[])),
        TransferState::Failed => {
            let reason = transfer.error.as_ref().map(explain).unwrap_or_default();
            Some(text("state.failed", &[("reason", &reason)]))
        }
        _ => None,
    }
}

fn is_visible(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_some_and(|window| window.is_focused().unwrap_or(false))
}

/// Shows a notification. An offer can be answered in it.
fn show(app: &AppHandle, title: &str, body: &str, offer: Option<String>) {
    let mut notification = Notification::new();
    notification
        .appname("FerryDrop")
        .icon("ferrydrop-app")
        .summary(title)
        .body(&shorten(body));
    if offer.is_some() {
        notification.timeout(Timeout::Never);
    }

    // Windows shows the name and the icon of the program with this identifier. It only knows installed
    // programs.
    #[cfg(windows)]
    if !tauri::is_dev() {
        notification.app_id(&app.config().identifier);
    }

    // Another device can cause many notifications. Offers are limited elsewhere.
    let count = OPEN.fetch_add(1, Ordering::Relaxed);
    if count >= MAX_OPEN && offer.is_none() {
        OPEN.fetch_sub(1, Ordering::Relaxed);
        return;
    }
    let app = app.clone();
    // Waiting for a click blocks, so every notification has its own thread.
    let thread = std::thread::Builder::new().spawn(move || {
        if let Err(error) = wait(&app, notification, offer) {
            tracing::warn!("cannot show a notification: {error}");
        }
        OPEN.fetch_sub(1, Ordering::Relaxed);
    });
    if let Err(error) = thread {
        OPEN.fetch_sub(1, Ordering::Relaxed);
        tracing::warn!("cannot show a notification: {error}");
    }
}

#[cfg(target_os = "linux")]
fn wait(
    app: &AppHandle,
    mut notification: Notification,
    offer: Option<String>,
) -> notify_rust::error::Result<()> {
    notification.action("default", &text("tray.open", &[]));
    if offer.is_some() {
        notification
            .action("decline", &text("decline", &[]))
            .action("accept", &text("accept", &[]));
    }
    let handle = notification.show()?;
    if let Some(offer) = &offer {
        shown(app).insert(offer.clone(), handle.id());
    }

    let mut action = String::new();
    handle.wait_for_action(|name| name.clone_into(&mut action));
    if let Some(offer) = offer {
        shown(app).remove(&offer);
        match action.as_str() {
            "accept" => answer(app, offer, true),
            "decline" => answer(app, offer, false),
            _ => {}
        }
    }
    if action == "default" {
        crate::desktop::show_window(app);
    }
    Ok(())
}

/// Other systems need more work for buttons, so there the user answers in the window.
#[cfg(not(target_os = "linux"))]
fn wait(
    _app: &AppHandle,
    notification: Notification,
    _offer: Option<String>,
) -> notify_rust::error::Result<()> {
    notification.show().map(|_| ())
}

#[cfg(target_os = "linux")]
fn answer(app: &AppHandle, offer: String, accept: bool) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let service = app.state::<Service>();
        let answered = async {
            let online = service.online().await?;
            Ok::<_, ServiceError>(online.node()?.answer(&offer, accept))
        };
        if let Err(error) = answered.await {
            tracing::warn!("the offer cannot be answered: {error}");
        }
        // The window also shows this offer.
        crate::emit(&app, &Event::OfferWithdrawn { id: offer });
    });
}

/// Replaces the notification of an offer that was answered elsewhere, or that is no longer valid.
#[cfg(target_os = "linux")]
pub fn dismiss(app: &AppHandle, offer: &str, reason: &str) {
    let Some(number) = shown(app).remove(offer) else {
        return;
    };
    let mut notification = Notification::new();
    notification
        .appname("FerryDrop")
        .icon("ferrydrop-app")
        .summary(reason)
        .id(number)
        .timeout(Timeout::Milliseconds(2000));
    std::thread::spawn(move || {
        if let Err(error) = notification.show() {
            tracing::warn!("cannot replace a notification: {error}");
        }
    });
}

/// Other systems remove old notifications themselves.
#[cfg(not(target_os = "linux"))]
pub fn dismiss(_app: &AppHandle, _offer: &str, _reason: &str) {}

#[cfg(target_os = "linux")]
fn shown(app: &AppHandle) -> std::sync::MutexGuard<'_, HashMap<String, u32>> {
    // The list is always valid, even if another thread stopped while it used it.
    app.state::<ShownOffers>()
        .inner()
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Makes a text from another device short, and safe for systems that understand HTML tags in it.
fn shorten(body: &str) -> String {
    let body = clean_text(body);
    let mut short: String = body.chars().take(MAX_BODY_CHARACTERS).collect();
    if short.len() < body.len() {
        short.push('…');
    }
    if cfg!(target_os = "linux") {
        short = short
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
    }
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_shortened() {
        assert_eq!(shorten(&"é".repeat(500)).chars().count(), 201);
        assert_eq!(shorten("hello"), "hello");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn texts_cannot_add_tags() {
        assert_eq!(
            shorten("<b>Tom & Jo</b>"),
            "&lt;b&gt;Tom &amp; Jo&lt;/b&gt;"
        );
    }
}
