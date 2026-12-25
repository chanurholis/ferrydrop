//! Reports the transfers of browsers.

use std::{net::IpAddr, path::PathBuf};

use ferrydrop_core::{Direction, Problem, Tracker, Transfer, TransferState};
use tokio::sync::OwnedSemaphorePermit;
use uuid::Uuid;

use crate::sharing::Share;

/// One file on its way to or from a browser.
///
/// A browser that leaves simply closes the connection. This is then dropped without a result, which
/// counts as cancelled.
pub(crate) struct BrowserTransfer {
    tracker: Tracker,
    ended: bool,
    _permit: OwnedSemaphorePermit,
}

impl BrowserTransfer {
    pub(crate) fn new(
        share: &Share,
        permit: OwnedSemaphorePermit,
        direction: Direction,
        browser: IpAddr,
        size: u64,
    ) -> Self {
        let transfer = Transfer {
            id: Uuid::new_v4().to_string(),
            direction,
            peer: format!("Browser ({browser})"),
            state: TransferState::Running,
            is_text: false,
            files_total: 1,
            files_done: 0,
            bytes_total: size,
            bytes_done: 0,
            bytes_per_second: 0,
            saved: Vec::new(),
            error: None,
        };
        Self {
            tracker: Tracker::new(transfer, share.events.clone()),
            ended: false,
            _permit: permit,
        }
    }

    pub(crate) fn add_bytes(&mut self, count: usize) {
        self.tracker.add_bytes(count as u64);
        let transfer = self.tracker.transfer();
        // The server does not say when the last part of a download was sent.
        let sent = transfer.direction == Direction::Send;
        if sent && transfer.bytes_done >= transfer.bytes_total {
            self.done(None);
        }
    }

    pub(crate) fn done(&mut self, saved: Option<PathBuf>) {
        if !self.ended {
            self.ended = true;
            self.tracker.file_done(saved);
            self.tracker.finish(TransferState::Done);
        }
    }

    pub(crate) fn failed(&mut self, error: Problem) {
        if !self.ended {
            self.ended = true;
            self.tracker.file_failed(error);
            self.tracker.finish(TransferState::Failed);
        }
    }
}

impl Drop for BrowserTransfer {
    fn drop(&mut self) {
        if !self.ended {
            self.tracker.finish(TransferState::Cancelled);
        }
    }
}
