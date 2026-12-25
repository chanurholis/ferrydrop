//! Counts the progress of one transfer and reports it.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use tokio::sync::mpsc;

use crate::{Event, Problem, Transfer, TransferState};

/// Reporting every chunk would flood the interface.
const REPORT_INTERVAL: Duration = Duration::from_millis(100);

/// Counts the progress of one transfer and reports it as events.
pub struct Tracker {
    transfer: Transfer,
    started: Instant,
    reported: Instant,
    active: Instant,
    events: mpsc::UnboundedSender<Event>,
}

impl Tracker {
    /// Reports the new transfer.
    pub fn new(transfer: Transfer, events: mpsc::UnboundedSender<Event>) -> Self {
        let now = Instant::now();
        let mut tracker = Self {
            transfer,
            started: now,
            reported: now,
            active: now,
            events,
        };
        tracker.report();
        tracker
    }

    /// The transfer as it is now.
    pub fn transfer(&self) -> &Transfer {
        &self.transfer
    }

    /// The receiver accepted this many files, so the transfer begins now.
    pub fn start(&mut self, files: usize, bytes: u64) {
        self.started = Instant::now();
        self.active = self.started;
        self.transfer.state = TransferState::Running;
        self.transfer.files_total = files;
        self.transfer.bytes_total = bytes;
        self.report();
    }

    /// Counts data that was sent or received.
    pub fn add_bytes(&mut self, count: u64) {
        self.active = Instant::now();
        self.transfer.bytes_done = self.transfer.bytes_done.saturating_add(count);
        if self.reported.elapsed() >= REPORT_INTERVAL {
            self.report();
        }
    }

    /// Counts a complete file. `saved` is where a received file was saved.
    pub fn file_done(&mut self, saved: Option<PathBuf>) {
        self.active = Instant::now();
        self.transfer.files_done += 1;
        self.transfer.saved.extend(saved);
        self.report();
    }

    /// Remembers the first problem. The transfer goes on with the next file.
    pub fn file_failed(&mut self, error: Problem) {
        self.active = Instant::now();
        self.transfer.error.get_or_insert(error);
    }

    /// Reports how the transfer ended.
    pub fn finish(&mut self, state: TransferState) {
        self.transfer.state = state;
        // A message is delivered without a file transfer, so it was not counted yet.
        if state == TransferState::Done {
            self.transfer.files_done = self.transfer.files_total;
            self.transfer.bytes_done = self.transfer.bytes_total;
        }
        self.report();
    }

    /// How long nothing has happened.
    pub fn idle(&self) -> Duration {
        self.active.elapsed()
    }

    fn report(&mut self) {
        self.reported = Instant::now();
        let milliseconds = self.started.elapsed().as_millis().max(1);
        let speed = u128::from(self.transfer.bytes_done) * 1000 / milliseconds;
        self.transfer.bytes_per_second = u64::try_from(speed).unwrap_or(u64::MAX);
        // Nobody listens any more when the app is closing.
        let _ = self.events.send(Event::Transfer {
            transfer: self.transfer.clone(),
        });
    }
}
