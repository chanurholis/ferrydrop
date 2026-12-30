//! User settings, kept in a TOML file that people can edit by hand.

use std::path::{Path, PathBuf};

use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};

use crate::config_file::{self, ConfigFileError};

const FILE_NAME: &str = "settings.toml";

/// The port that LocalSend devices use by default.
pub const DEFAULT_PORT: u16 = 53317;

/// What the user can change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// The name other devices see.
    pub device_name: String,
    /// Where received files are saved.
    pub download_dir: PathBuf,
    /// The network port to listen on.
    pub port: u16,
    /// Whether the app keeps receiving after its window was closed.
    pub keep_running: bool,
    /// Whether other devices can find this one and send files to it.
    pub visible: bool,
    /// The language of the app.
    pub language: Language,
}

/// A language that the user can choose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// The language of the system, or English if the app has no translation for it.
    #[default]
    System,
    /// English.
    English,
    /// Bahasa Indonesia.
    Indonesian,
}

impl Default for Settings {
    fn default() -> Self {
        let name = gethostname::gethostname().to_string_lossy().into_owned();
        Self {
            device_name: if name.is_empty() {
                "FerryDrop".to_owned()
            } else {
                name
            },
            download_dir: default_download_dir(),
            port: DEFAULT_PORT,
            keep_running: true,
            visible: true,
            language: Language::System,
        }
    }
}

impl Settings {
    /// Loads the settings from `dir`. Missing values, or a missing file, use the defaults.
    pub fn load(dir: &Path) -> Result<Self, ConfigFileError> {
        config_file::load(dir, FILE_NAME)
    }

    /// Saves the settings to `dir`. A crash while saving leaves the old file in place.
    pub fn save(&self, dir: &Path) -> Result<(), ConfigFileError> {
        config_file::save(dir, FILE_NAME, self)
    }
}

/// The folder for settings and the device identity, or `None` if the system has no home folder.
pub fn default_config_dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "ferrydrop").map(|dirs| dirs.config_dir().to_path_buf())
}

fn default_download_dir() -> PathBuf {
    UserDirs::new()
        .map(|dirs| match dirs.download_dir() {
            Some(downloads) => downloads.to_path_buf(),
            None => dirs.home_dir().join("Downloads"),
        })
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn uses_defaults_when_there_is_no_file() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(Settings::load(dir.path()).unwrap(), Settings::default());
    }

    #[test]
    fn loads_what_was_saved() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings {
            device_name: "Living room".to_owned(),
            download_dir: PathBuf::from("inbox"),
            port: 40000,
            keep_running: false,
            visible: false,
            language: Language::Indonesian,
        };

        settings.save(dir.path()).unwrap();

        assert_eq!(Settings::load(dir.path()).unwrap(), settings);
    }

    #[test]
    fn fills_in_values_that_are_missing_from_the_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE_NAME), "device_name = \"Desk\"\n").unwrap();

        let settings = Settings::load(dir.path()).unwrap();

        assert_eq!(settings.device_name, "Desk");
        assert_eq!(settings.port, DEFAULT_PORT);
    }

    #[test]
    fn reports_a_mistake_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE_NAME), "port = \"many\"\n").unwrap();

        let result = Settings::load(dir.path());

        assert!(matches!(result, Err(ConfigFileError::Invalid { .. })));
    }
}
