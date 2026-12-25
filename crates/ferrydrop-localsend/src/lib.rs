//! Finds devices and shares files with the LocalSend protocol.
//!
//! A [`Node`] is this device on the network. It reports everything that happens as an
//! [`Event`](ferrydrop_core::Event).

mod convert;
mod discovery;
mod node;

pub use node::{Node, NodeConfig, NodeError};
