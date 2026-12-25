//! Finds the addresses that other devices can use.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// Networks inside this computer, such as those of containers. Other devices cannot reach them.
const VIRTUAL_INTERFACES: [&str; 6] = ["br-", "docker", "lxc", "podman", "veth", "virbr"];

/// The addresses of this device in its local networks. The most useful one is first.
pub(crate) fn local_addresses() -> Vec<Ipv4Addr> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_else(|error| {
        tracing::warn!("cannot read the network addresses of this device: {error}");
        Vec::new()
    });
    let mut addresses: Vec<Ipv4Addr> = interfaces
        .into_iter()
        .filter(|interface| !interface.is_loopback() && !is_virtual(&interface.name))
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(address) if !address.is_link_local() => Some(address),
            _ => None,
        })
        .collect();
    addresses.sort_unstable();
    addresses.dedup();

    let main = main_address();
    addresses.sort_by_key(|address| Some(*address) != main);
    addresses
}

fn is_virtual(name: &str) -> bool {
    VIRTUAL_INTERFACES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

/// The address used for the internet, which is usually the one in the local network.
fn main_address() -> Option<Ipv4Addr> {
    // Connecting a UDP socket only chooses a route. It sends nothing.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) => Some(address),
        IpAddr::V6(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_networks_inside_this_computer() {
        assert!(is_virtual("docker0"));
        assert!(is_virtual("br-1a2b3c"));
        assert!(!is_virtual("wlan0"));
        assert!(!is_virtual("bridge100"));
    }

    #[test]
    fn never_returns_an_address_that_others_cannot_use() {
        assert!(
            local_addresses()
                .iter()
                .all(|address| !address.is_loopback() && !address.is_link_local())
        );
    }
}
