//! What the app and the command line need to know about.

use serde::Serialize;

use crate::{Device, Offer, Sender, Transfer, Trust};

/// Something that happened while sharing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// The list of nearby devices changed. It always holds every device.
    Devices {
        /// All devices that can receive files now.
        devices: Vec<Device>,
    },
    /// Another device wants to send files and waits for an answer.
    Offer {
        /// What is offered.
        offer: Offer,
    },
    /// The sender took back an offer before it was answered.
    OfferWithdrawn {
        /// The offer that is no longer valid.
        id: String,
    },
    /// Another device sent a text or a link.
    Message {
        /// Who sent it.
        sender: Sender,
        /// Whether the user trusts the sender.
        trust: Trust,
        /// The text. It can hold anything, so clean it before showing it in a terminal.
        text: String,
    },
    /// A transfer started, moved forward or ended.
    Transfer {
        /// The transfer as it is now.
        transfer: Transfer,
    },
    /// The page for browsers was closed.
    SharingEnded {
        /// Why it was closed.
        reason: SharingEnd,
    },
}

/// Why the page for browsers was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SharingEnd {
    /// The user stopped sharing.
    Stopped,
    /// Nobody used the page for a while.
    Unused,
    /// Someone entered a wrong PIN too often.
    WrongPin,
}
