//! What the app and the command line need to know about.

use serde::Serialize;

use crate::Device;

/// Something that happened while sharing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// The list of nearby devices changed. It always holds every device.
    Devices {
        /// All devices that can receive files now.
        devices: Vec<Device>,
    },
}
