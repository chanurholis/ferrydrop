//! Shares files with devices that only have a web browser.
//!
//! [`Sharing`] serves a small page at a random link. The browser can download the shared files and
//! upload its own. The page uses plain HTTP, because browsers reject certificates that no authority
//! signed. Everyone who can read the traffic of the network can therefore see the files.

mod address;
mod page;
mod server;
mod sharing;
mod transfer;

#[cfg(test)]
mod tests;

pub use sharing::{Link, Sharing, SharingConfig, SharingError};
