//! Remembers the devices that may send files without a question.

use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::{
    config_file::{self, ConfigFileError},
    text::visible_name,
};

const FILE_NAME: &str = "trusted.toml";

/// A device that the user trusts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedDevice {
    /// The proven identity of the device. Names are not enough, because anyone can use any name.
    pub id: String,
    /// The name that the device had when the user decided to trust it.
    pub name: String,
}

/// What is known about a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// The user trusts this device.
    Trusted,
    /// The user did not decide to trust this device.
    Unknown,
    /// It uses the name of a trusted device, but it is a different one. Either the app was installed
    /// again on the trusted device, or somebody pretends to be it.
    Changed,
}

#[derive(Default, Serialize, Deserialize)]
struct Content {
    #[serde(default)]
    devices: Vec<TrustedDevice>,
}

/// The trusted devices, stored in the settings folder.
pub struct TrustStore {
    dir: PathBuf,
    content: Mutex<Content>,
}

impl TrustStore {
    /// Loads the trusted devices from `dir`.
    pub fn load(dir: &Path) -> Result<Self, ConfigFileError> {
        Ok(Self {
            dir: dir.to_owned(),
            content: Mutex::new(config_file::load(dir, FILE_NAME)?),
        })
    }

    /// All trusted devices.
    pub fn devices(&self) -> Vec<TrustedDevice> {
        self.content.lock().devices.clone()
    }

    /// What is known about the device that says it is called `name`. `id` is its proven identity.
    pub fn check(&self, name: &str, id: Option<&str>) -> Trust {
        let name = visible_name(name);
        let content = self.content.lock();
        let mut devices = content.devices.iter();
        if devices.clone().any(|device| Some(device.id.as_str()) == id) {
            Trust::Trusted
        } else if devices.any(|device| visible_name(&device.name) == name) {
            Trust::Changed
        } else {
            Trust::Unknown
        }
    }

    /// Trusts a device from now on.
    pub fn add(&self, device: TrustedDevice) -> Result<(), ConfigFileError> {
        self.change(|devices| {
            devices.retain(|known| known.id != device.id);
            devices.push(device);
        })
    }

    /// Stops trusting a device.
    pub fn remove(&self, id: &str) -> Result<(), ConfigFileError> {
        self.change(|devices| devices.retain(|device| device.id != id))
    }

    fn change(&self, change: impl FnOnce(&mut Vec<TrustedDevice>)) -> Result<(), ConfigFileError> {
        let mut content = self.content.lock();
        let mut changed = Content {
            devices: content.devices.clone(),
        };
        change(&mut changed.devices);
        config_file::save(&self.dir, FILE_NAME, &changed)?;
        *content = changed;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone() -> TrustedDevice {
        TrustedDevice {
            id: "AB12".to_owned(),
            name: "Phone".to_owned(),
        }
    }

    #[test]
    fn trusts_only_the_proven_identity() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrustStore::load(dir.path()).unwrap();
        assert_eq!(store.check("Phone", Some("AB12")), Trust::Unknown);

        store.add(phone()).unwrap();

        assert_eq!(store.check("New name", Some("AB12")), Trust::Trusted);
        assert_eq!(store.check("Phone", Some("CD34")), Trust::Changed);
        assert_eq!(store.check("Phone", None), Trust::Changed);
        assert_eq!(store.check("Tablet", Some("CD34")), Trust::Unknown);
    }

    #[test]
    fn remembers_the_devices() {
        let dir = tempfile::tempdir().unwrap();
        TrustStore::load(dir.path()).unwrap().add(phone()).unwrap();

        let store = TrustStore::load(dir.path()).unwrap();
        store.add(phone()).unwrap();
        assert_eq!(store.devices(), [phone()]);

        store.remove("AB12").unwrap();
        assert!(TrustStore::load(dir.path()).unwrap().devices().is_empty());
    }
}
