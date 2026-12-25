//! Shared logic for FerryDrop.
//!
//! This crate has no interface code, so the app and the command line can both use it.

pub mod identity;
pub mod settings;
pub mod storage;

pub use identity::Identity;
pub use settings::Settings;
pub use storage::FileStore;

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
