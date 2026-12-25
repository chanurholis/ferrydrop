//! Writes a file while it is being received.

use std::{io, path::PathBuf, time::SystemTime};

use sha2::{Digest, Sha256};
use tokio::{
    fs::{File, OpenOptions},
    io::{AsyncWriteExt, BufWriter},
};

use crate::storage::{FileStore, PartialFile, StorageError};

const WRITE_BUFFER: usize = 1024 * 1024;

/// Why a file could not be received.
#[derive(Debug, thiserror::Error)]
pub enum IncomingError {
    /// The file could not be created or renamed.
    #[error("{0}")]
    Storage(#[from] StorageError),
    /// The content could not be written.
    #[error("cannot write the file: {0}")]
    Write(#[from] io::Error),
    /// There is more content than announced.
    #[error("the sender sent more data than announced")]
    TooLong,
    /// The content ended too early.
    #[error("the sender stopped before the file was complete")]
    TooShort,
    /// The content does not have the announced hash.
    #[error("the file was damaged on the way")]
    Damaged,
}

/// What the sender says about a file.
#[derive(Clone, Debug, Default)]
pub struct FileInfo {
    /// The name. It may contain folders, and unsafe parts are removed.
    pub name: String,
    /// The size in bytes.
    pub size: u64,
    /// The SHA-256 hash as hexadecimal text, if known.
    pub sha256: Option<String>,
    /// When the file was last changed, if known.
    pub modified: Option<SystemTime>,
}

/// A file that is being received. Unless it is finished, nothing stays on the disk.
pub struct IncomingFile {
    // This must be the first field. It is closed first, and Windows cannot delete an open file.
    output: BufWriter<File>,
    partial: PartialFile,
    info: FileInfo,
    hash: Option<Sha256>,
    written: u64,
}

impl IncomingFile {
    /// Creates an empty file in `store`.
    pub async fn create(store: &FileStore, info: FileInfo) -> Result<Self, IncomingError> {
        let partial = store.begin(&info.name)?;
        // The file already exists. Creating it here could bring it back after the transfer was
        // cancelled, because the system may do this a moment after the cancelled code was dropped.
        let output = OpenOptions::new().write(true).open(partial.path()).await?;
        Ok(Self {
            partial,
            output: BufWriter::with_capacity(WRITE_BUFFER, output),
            hash: info.sha256.as_ref().map(|_| Sha256::new()),
            info,
            written: 0,
        })
    }

    /// Adds the next part of the content.
    pub async fn write(&mut self, chunk: &[u8]) -> Result<(), IncomingError> {
        self.written = self.written.saturating_add(chunk.len() as u64);
        if self.written > self.info.size {
            return Err(IncomingError::TooLong);
        }
        if let Some(hash) = &mut self.hash {
            hash.update(chunk);
        }
        self.output.write_all(chunk).await?;
        Ok(())
    }

    /// Checks the content and gives the file its final name. An existing file is never replaced.
    pub async fn finish(mut self) -> Result<PathBuf, IncomingError> {
        self.output.flush().await?;
        if self.written != self.info.size {
            return Err(IncomingError::TooShort);
        }
        if let (Some(hash), Some(expected)) = (self.hash, &self.info.sha256) {
            let actual: String = hash
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(IncomingError::Damaged);
            }
        }

        let file = self.output.into_inner().into_std().await;
        if let Some(modified) = self.info.modified {
            // The date is nice to have. Some file systems cannot store every date.
            let _ = file.set_modified(modified);
        }
        // Windows cannot rename a file that is still open.
        drop(file);
        Ok(self.partial.finish()?)
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, time::Duration};

    use super::*;

    const HELLO_SHA256: &str = "2CF24DBA5FB0A30E26E83B2AC5B9E29E1B161E5C1FA7425E73043362938B9824";

    async fn receive(
        dir: &std::path::Path,
        info: FileInfo,
        chunks: &[&str],
    ) -> Result<PathBuf, IncomingError> {
        let mut file = IncomingFile::create(&FileStore::new(dir), info).await?;
        for chunk in chunks {
            file.write(chunk.as_bytes()).await?;
        }
        file.finish().await
    }

    fn hello() -> FileInfo {
        FileInfo {
            name: "hello.txt".to_owned(),
            size: 5,
            sha256: Some(HELLO_SHA256.to_owned()),
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000)),
        }
    }

    #[tokio::test]
    async fn saves_the_content_and_the_date() {
        let dir = tempfile::tempdir().unwrap();

        let path = receive(dir.path(), hello(), &["he", "llo"]).await.unwrap();

        assert_eq!(path, dir.path().join("hello.txt"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "hello");
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(Some(modified), hello().modified);
    }

    #[tokio::test]
    async fn keeps_nothing_when_the_content_is_wrong() {
        let dir = tempfile::tempdir().unwrap();

        let too_long = receive(dir.path(), hello(), &["hello", "!"]).await;
        let too_short = receive(dir.path(), hello(), &["hell"]).await;
        let damaged = receive(dir.path(), hello(), &["jello"]).await;

        assert!(matches!(too_long, Err(IncomingError::TooLong)));
        assert!(matches!(too_short, Err(IncomingError::TooShort)));
        assert!(matches!(damaged, Err(IncomingError::Damaged)));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn keeps_nothing_when_it_is_cancelled_at_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());

        for _ in 0..100 {
            let create = IncomingFile::create(&store, hello());
            // This starts to open the file, and gives up right away.
            let _ = tokio::time::timeout(Duration::ZERO, create).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;

        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
