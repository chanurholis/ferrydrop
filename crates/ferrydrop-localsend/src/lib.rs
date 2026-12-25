//! Finds devices and shares files with the LocalSend protocol.
//!
//! A [`Node`] is this device on the network. It reports everything that happens as an
//! [`Event`](ferrydrop_core::Event).

mod convert;
mod discovery;
mod node;
mod receive;
mod send;
mod tracker;

pub use node::{Node, NodeConfig, NodeError};
pub use send::Content;
