//! Finds the Wi-Fi hardware of this computer.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// A USB adapter that can join the Wi-Fi link of AirDrop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adapter {
    /// The chip inside. Shops often use other names.
    pub chip: &'static str,
    /// The USB ID, as shown by `lsusb`.
    pub id: &'static str,
}

/// The adapters that work with AirDrop according to the users of Owly.
pub const SUPPORTED_ADAPTERS: [Adapter; 4] = [
    Adapter {
        chip: "MediaTek MT7612U",
        id: "0e8d:7612",
    },
    Adapter {
        chip: "Realtek RTL8812BU",
        id: "2357:0138",
    },
    Adapter {
        chip: "Realtek RTL8852BU",
        id: "35bc:0108",
    },
    Adapter {
        chip: "Atheros AR9271",
        id: "0cf3:9271",
    },
];

/// A Wi-Fi card that the system can use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiCard {
    /// The name of its network interface, such as `wlan0`.
    pub interface: String,
    /// The driver, such as `brcmfmac`.
    pub driver: Option<String>,
    /// The PCI or USB ID, such as `14e4:43ba`.
    pub id: Option<String>,
}

/// The Wi-Fi hardware of this computer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hardware {
    /// All Wi-Fi cards that the system can use.
    pub cards: Vec<WifiCard>,
    /// The adapters that can use AirDrop. They are listed even if the system has no driver for them.
    pub airdrop_adapters: Vec<Adapter>,
}

impl Hardware {
    /// Finds the hardware. The result is empty on systems other than Linux.
    pub fn find() -> Self {
        Self::find_in(Path::new("/sys"))
    }

    fn find_in(sys: &Path) -> Self {
        let mut cards: Vec<WifiCard> = entries(&sys.join("class/net"))
            .filter(|interface| interface.join("phy80211").exists())
            .map(|interface| card(&interface))
            .collect();
        cards.sort_by(|first, second| first.interface.cmp(&second.interface));

        let connected: Vec<String> = entries(&sys.join("bus/usb/devices"))
            .filter_map(|device| usb_id(&device))
            .collect();
        let airdrop_adapters = SUPPORTED_ADAPTERS
            .into_iter()
            .filter(|adapter| connected.iter().any(|id| id == adapter.id))
            .collect();
        Self {
            cards,
            airdrop_adapters,
        }
    }
}

fn card(interface: &Path) -> WifiCard {
    // A USB device has several functions. The network interface belongs to one of them, and the ID to
    // the device, which is the folder above.
    let device = interface.join("device").canonicalize().ok();
    let id = device
        .as_deref()
        .and_then(|device| pci_id(device).or_else(|| usb_id(device.parent()?)));
    let driver = interface
        .join("device/driver")
        .canonicalize()
        .ok()
        .and_then(|driver| file_name(&driver));
    WifiCard {
        interface: file_name(interface).unwrap_or_default(),
        driver,
        id,
    }
}

fn pci_id(device: &Path) -> Option<String> {
    join_id(&device.join("vendor"), &device.join("device"))
}

fn usb_id(device: &Path) -> Option<String> {
    join_id(&device.join("idVendor"), &device.join("idProduct"))
}

fn join_id(vendor: &Path, product: &Path) -> Option<String> {
    let read = |path: &Path| {
        let text = fs::read_to_string(path).ok()?;
        Some(text.trim().trim_start_matches("0x").to_lowercase())
    };
    Some(format!("{}:{}", read(vendor)?, read(product)?))
}

/// The paths in a folder, or nothing if it does not exist.
fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
}

fn file_name(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().into_owned())
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn write(folder: &Path, files: &[(&str, &str)]) {
        fs::create_dir_all(folder).unwrap();
        for (name, text) in files {
            fs::write(folder.join(name), format!("{text}\n")).unwrap();
        }
    }

    /// Adds a network interface that belongs to `device`.
    fn add_interface(sys: &Path, name: &str, device: &Path, driver: &str) {
        let interface = sys.join("class/net").join(name);
        let driver = sys.join("drivers").join(driver);
        fs::create_dir_all(interface.join("phy80211")).unwrap();
        fs::create_dir_all(&driver).unwrap();
        symlink(device, interface.join("device")).unwrap();
        symlink(driver, device.join("driver")).unwrap();
    }

    #[test]
    fn finds_a_built_in_card() {
        let sys = tempfile::tempdir().unwrap();
        let device = sys.path().join("devices/pci/0000:03:00.0");
        write(&device, &[("vendor", "0x14e4"), ("device", "0x43ba")]);
        add_interface(sys.path(), "wlp3s0", &device, "brcmfmac");
        // A cable connection is not a Wi-Fi card.
        fs::create_dir_all(sys.path().join("class/net/eth0")).unwrap();

        let hardware = Hardware::find_in(sys.path());

        let card = WifiCard {
            interface: "wlp3s0".to_owned(),
            driver: Some("brcmfmac".to_owned()),
            id: Some("14e4:43ba".to_owned()),
        };
        assert_eq!(hardware.cards, [card]);
        assert_eq!(hardware.airdrop_adapters, []);
    }

    #[test]
    fn finds_a_supported_usb_adapter() {
        let sys = tempfile::tempdir().unwrap();
        let device = sys.path().join("bus/usb/devices/1-2");
        write(&device, &[("idVendor", "0e8d"), ("idProduct", "7612")]);
        let function = device.join("1-2:1.0");
        fs::create_dir(&function).unwrap();
        add_interface(sys.path(), "wlan1", &function, "mt76x2u");

        let hardware = Hardware::find_in(sys.path());

        assert_eq!(hardware.cards[0].id.as_deref(), Some("0e8d:7612"));
        assert_eq!(hardware.airdrop_adapters, [SUPPORTED_ADAPTERS[0]]);
    }

    #[test]
    fn finds_nothing_on_other_systems() {
        assert_eq!(Hardware::find_in(Path::new("missing")), Hardware::default());
    }
}
