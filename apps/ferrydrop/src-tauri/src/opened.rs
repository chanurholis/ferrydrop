//! Files and texts that other apps open with this one, such as a file manager or a photo app.

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// Tells the window that something is waiting.
const EVENT: &str = "opened";

/// What another app opened with this one.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Opened {
    pub files: Vec<PathBuf>,
    pub text: Option<String>,
    /// Why something could not be opened.
    pub error: Option<String>,
}

/// Everything that was opened, until the window takes it.
#[derive(Default)]
pub struct Inbox(Mutex<Opened>);

impl Inbox {
    /// Starts with files from the command line.
    #[cfg(desktop)]
    pub fn with_files(files: Vec<PathBuf>) -> Self {
        Self(Mutex::new(Opened {
            files,
            ..Opened::default()
        }))
    }

    /// Returns everything and forgets it.
    pub fn take(&self) -> Opened {
        std::mem::take(&mut *self.lock())
    }

    fn add(&self, opened: Opened) {
        let mut waiting = self.lock();
        waiting.files.extend(opened.files);
        waiting.text = opened.text.or(waiting.text.take());
        waiting.error = opened.error.or(waiting.error.take());
    }

    fn lock(&self) -> MutexGuard<'_, Opened> {
        // The content is always valid, even if another thread stopped while it used it.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Keeps something for the window, and tells the window about it.
pub fn add(app: &AppHandle, opened: Opened) {
    app.state::<Inbox>().add(opened);
    if let Err(error) = app.emit(EVENT, ()) {
        tracing::warn!("the window was not told about opened files: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_taken_once() {
        let inbox = Inbox::default();
        let file = |name: &str| Opened {
            files: vec![PathBuf::from(name)],
            ..Opened::default()
        };
        inbox.add(file("a"));
        inbox.add(Opened {
            text: Some("hello".to_owned()),
            ..Opened::default()
        });
        inbox.add(file("b"));

        let opened = inbox.take();

        assert_eq!(opened.files, [PathBuf::from("a"), PathBuf::from("b")]);
        assert_eq!(opened.text.as_deref(), Some("hello"));
        assert_eq!(inbox.take(), Opened::default());
    }
}
