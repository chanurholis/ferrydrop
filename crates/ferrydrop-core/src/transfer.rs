//! Files that are offered, sent and received.

use std::path::PathBuf;

use serde::Serialize;

use crate::{Problem, Trust};

/// Another device wants to send files. Nothing is saved until the offer is accepted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Offer {
    /// Identifies the offer, and later the transfer.
    pub id: String,
    /// Who wants to send.
    pub sender: Sender,
    /// What is known about the sender. Offers from trusted devices are accepted without a question.
    pub trust: Trust,
    /// What they want to send.
    pub files: Vec<OfferedFile>,
    /// The size of all files together.
    pub total_bytes: u64,
}

/// The device that sends something.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Sender {
    /// The name chosen by its owner. Anyone can choose any name.
    pub name: String,
    /// The proven identity of the device, or `None` if it did not prove who it is.
    pub id: Option<String>,
    /// The network address.
    pub address: String,
}

/// One file in an offer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OfferedFile {
    /// The name the file will have, including folders.
    pub name: String,
    /// The size in bytes.
    pub size: u64,
}

/// The progress of a transfer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Transfer {
    /// Identifies the transfer.
    pub id: String,
    /// Whether this device sends or receives.
    pub direction: Direction,
    /// The name of the other device.
    pub peer: String,
    /// What is happening now.
    pub state: TransferState,
    /// Whether this is a text or a link instead of files. It then counts as one file.
    pub is_text: bool,
    /// How many files there are.
    pub files_total: usize,
    /// How many files are complete.
    pub files_done: usize,
    /// The size of all files together.
    pub bytes_total: u64,
    /// How much was transferred so far.
    pub bytes_done: u64,
    /// The average speed.
    pub bytes_per_second: u64,
    /// Where received files were saved.
    pub saved: Vec<PathBuf>,
    /// Why the transfer failed.
    pub error: Option<Problem>,
}

impl Transfer {
    /// The time left in seconds, if it can be estimated.
    pub fn seconds_left(&self) -> Option<u64> {
        let left = self.bytes_total.saturating_sub(self.bytes_done);
        left.checked_div(self.bytes_per_second)
    }
}

/// Which way the files go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// From this device to another one.
    Send,
    /// From another device to this one.
    Receive,
}

/// The state of a transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferState {
    /// The other person has not answered yet.
    Waiting,
    /// Files are being transferred.
    Running,
    /// All files arrived.
    Done,
    /// The other person said no.
    Refused,
    /// One side stopped the transfer.
    Cancelled,
    /// Something went wrong.
    Failed,
}

impl TransferState {
    /// Whether nothing more will happen.
    pub fn is_final(self) -> bool {
        !matches!(self, Self::Waiting | Self::Running)
    }
}
