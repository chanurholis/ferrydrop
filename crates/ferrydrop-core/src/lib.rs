//! Shared logic for FerryDrop.
//!
//! This crate has no interface code, so the app and the command line can both use it.

pub mod device;
pub mod event;
pub mod identity;
pub mod incoming;
pub mod settings;
pub mod storage;
pub mod text;
pub mod tracker;
pub mod transfer;

pub use device::{Device, DeviceKind};
pub use event::{Event, SharingEnd};
pub use identity::Identity;
pub use incoming::{FileInfo, IncomingFile};
pub use settings::Settings;
pub use storage::FileStore;
pub use tracker::Tracker;
pub use transfer::{Direction, Offer, OfferedFile, Sender, Transfer, TransferState};

/// The FerryDrop version. All crates and the app share it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_has_three_numbers() {
        let parts: Vec<u64> = VERSION
            .split('.')
            .map(|part| part.parse().unwrap())
            .collect();

        assert_eq!(parts.len(), 3);
    }
}
