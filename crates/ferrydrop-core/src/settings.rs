//! User settings, kept in a TOML file that people can edit by hand.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "settings.toml";

/// The port that LocalSend devices use by default.
pub const DEFAULT_PORT: u16 = 53317;

/// Why the settings could not be loaded or saved.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The settings file could not be read or written.
    #[error("cannot access the settings file {path}")]
    File {
        /// The file that failed.
        path: PathBuf,
        /// The reason.
        source: io::Error,
    },
    /// The settings file has a mistake in it.
    #[error("the settings file {path} is not valid: {message}")]
    Invalid {
        /// The file with the mistake.
        path: PathBuf,
        /// What is wrong.
        message: String,
    },
}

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
        }
    }
}

impl Settings {
    /// Loads the settings from `dir`. Missing values, or a missing file, use the defaults.
    pub fn load(dir: &Path) -> Result<Self, SettingsError> {
        let path = dir.join(FILE_NAME);
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|error| SettingsError::Invalid {
                path,
                message: error.message().to_owned(),
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(SettingsError::File { path, source }),
        }
    }

    /// Saves the settings to `dir`. A crash while saving leaves the old file in place.
    pub fn save(&self, dir: &Path) -> Result<(), SettingsError> {
        let path = dir.join(FILE_NAME);
        self.write(dir, &path)
            .map_err(|source| SettingsError::File { path, source })
    }

    fn write(&self, dir: &Path, path: &Path) -> io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(text.as_bytes())?;
        file.persist(path)?;
        Ok(())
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

        assert!(matches!(result, Err(SettingsError::Invalid { .. })));
    }
}
