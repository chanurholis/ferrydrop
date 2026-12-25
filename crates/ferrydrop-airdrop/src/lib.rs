//! Native AirDrop on Linux.
//!
//! AirDrop uses a special Wi-Fi link called AWDL. Most Wi-Fi cards cannot join it on Linux. For now,
//! this crate only finds out whether this computer has a card that can.

pub mod wifi;

pub use wifi::{Adapter, Hardware, WifiCard};
