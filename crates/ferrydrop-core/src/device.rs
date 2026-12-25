//! Other devices on the network.

use serde::Serialize;

/// A device that can receive files now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Device {
    /// The fingerprint of the certificate of the device. It stays the same when the name changes.
    pub id: String,
    /// The name chosen by its owner.
    pub name: String,
    /// What kind of device it is.
    pub kind: DeviceKind,
    /// The model or system, such as "iPhone" or "Windows".
    pub model: Option<String>,
    /// The network address.
    pub address: String,
}

/// The kinds of devices, used to pick an icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    /// A phone or tablet.
    Phone,
    /// A desktop or laptop computer.
    Computer,
    /// A web browser.
    Browser,
    /// A device without a screen.
    Server,
}
