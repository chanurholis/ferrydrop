//! Reads and writes the files in the settings folder.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde::{Serialize, de::DeserializeOwned};

/// Why a settings file could not be used.
#[derive(Debug, thiserror::Error)]
pub enum ConfigFileError {
    /// The file or its folder could not be read or written.
    #[error("cannot access the settings file {path}: {source}")]
    File {
        /// The settings file.
        path: PathBuf,
        /// The reason.
        source: io::Error,
    },
    /// The file has a mistake.
    #[error("the settings file {path} is not valid: {message}")]
    Invalid {
        /// The settings file.
        path: PathBuf,
        /// What is wrong.
        message: String,
    },
}

/// Reads `name` in `dir`. Returns the default value if the file does not exist.
pub(crate) fn load<T: Default + DeserializeOwned>(
    dir: &Path,
    name: &str,
) -> Result<T, ConfigFileError> {
    let path = dir.join(name);
    match fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text).map_err(|error| ConfigFileError::Invalid {
            path,
            message: error.message().to_owned(),
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(source) => Err(ConfigFileError::File { path, source }),
    }
}

/// Replaces `name` in `dir`. The old file stays complete if this fails.
pub(crate) fn save<T: Serialize>(dir: &Path, name: &str, value: &T) -> Result<(), ConfigFileError> {
    let path = dir.join(name);
    write(dir, &path, value).map_err(|source| ConfigFileError::File { path, source })
}

fn write<T: Serialize>(dir: &Path, path: &Path, value: &T) -> io::Result<()> {
    let text = toml::to_string_pretty(value).map_err(io::Error::other)?;
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(text.as_bytes())?;
    file.persist(path)?;
    Ok(())
}
