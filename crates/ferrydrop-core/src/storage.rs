//! Saves received files without trusting anything the sender says about them.

use std::{
    ffi::OsStr,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use tempfile::TempPath;

use crate::text::is_misleading;

const FALLBACK_NAME: &str = "file";

/// Most file systems allow 255 bytes. The rest leaves room for a number such as " (12)".
const MAX_NAME_BYTES: usize = 240;

/// Stops a sender from creating a very deep folder tree.
const MAX_DEPTH: usize = 32;

/// Keeps some space free, because a full disk causes problems for the whole system.
const RESERVED_SPACE: u64 = 64 * 1024 * 1024;

/// Names that Windows does not allow, with or without an extension.
const RESERVED_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Why a file could not be saved.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// The disk does not have enough space.
    #[error("not enough disk space: {needed} bytes are needed and {available} are available")]
    NotEnoughSpace {
        /// The size of the transfer in bytes.
        needed: u64,
        /// The free space that may be used, in bytes.
        available: u64,
    },
    /// The file system reported an error.
    #[error("cannot save to {path}")]
    File {
        /// The file or folder that failed.
        path: PathBuf,
        /// The reason.
        source: io::Error,
    },
}

/// The folder where received files are saved.
#[derive(Clone, Debug)]
pub struct FileStore {
    root: PathBuf,
}

/// A file that is still being received. It is deleted when dropped, unless it is finished.
#[derive(Debug)]
pub struct PartialFile {
    temporary: TempPath,
    target: PathBuf,
}

impl FileStore {
    /// Uses `root` as the folder for received files. The folder is created when it is needed.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The folder where files are saved.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Checks that `needed` bytes fit on the disk.
    pub fn check_space(&self, needed: u64) -> Result<(), StorageError> {
        create_dir(&self.root)?;
        let free = fs4::available_space(&self.root).map_err(|source| StorageError::File {
            path: self.root.clone(),
            source,
        })?;
        let available = free.saturating_sub(RESERVED_SPACE);

        if needed > available {
            return Err(StorageError::NotEnoughSpace { needed, available });
        }
        Ok(())
    }

    /// Starts a new file. `name` comes from the sender and may contain folders.
    pub fn begin(&self, name: &str) -> Result<PartialFile, StorageError> {
        let target = self.root.join(safe_path(name));
        let folder = target.parent().unwrap_or(&self.root);
        create_dir(folder)?;

        let mut builder = tempfile::Builder::new();
        builder.prefix(".ferrydrop-").suffix(".part");
        // Temporary files are private by default, but received files should follow the user's umask.
        #[cfg(unix)]
        let permissions = {
            use std::os::unix::fs::PermissionsExt;
            fs::Permissions::from_mode(0o666)
        };
        #[cfg(unix)]
        builder.permissions(permissions);

        let temporary = builder
            .tempfile_in(folder)
            .map_err(|source| StorageError::File {
                path: folder.to_path_buf(),
                source,
            })?
            .into_temp_path();

        Ok(PartialFile { temporary, target })
    }
}

impl PartialFile {
    /// Where to write the content while the file is being received.
    pub fn path(&self) -> &Path {
        &self.temporary
    }

    /// Gives the file its final name and returns it. An existing file is never replaced.
    pub fn finish(self) -> Result<PathBuf, StorageError> {
        let Self { temporary, target } = self;

        let mut number = 0;
        loop {
            let path = numbered(&target, number);
            // An empty file reserves the name. This works everywhere, but renaming without replacing
            // does not, for example on Android and on some network drives.
            match File::create_new(&path) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    number += 1;
                    continue;
                }
                Err(source) => return Err(StorageError::File { path, source }),
            }
            return match temporary.persist(&path) {
                Ok(()) => Ok(path),
                Err(failed) => {
                    // Nothing can be done if this fails too. The first problem is the important one.
                    let _ = fs::remove_file(&path);
                    Err(StorageError::File {
                        path,
                        source: failed.error,
                    })
                }
            };
        }
    }
}

/// Turns a name from the network into a relative path that cannot leave the chosen folder.
pub fn safe_path(name: &str) -> PathBuf {
    let parts: Vec<String> = name
        .split(['/', '\\'])
        .filter(|part| !matches!(part.trim(), "" | "." | ".."))
        .map(safe_name)
        .collect();

    // Keep the last parts, because they hold the file name.
    let skipped = parts.len().saturating_sub(MAX_DEPTH);
    let mut parts = parts.into_iter().skip(skipped);
    let Some(first) = parts.next() else {
        return PathBuf::from(FALLBACK_NAME);
    };
    // Hidden files at the top are special if somebody saves to the home folder: programs start or
    // change with them. Inside a received folder they are harmless.
    let first = match first.strip_prefix('.') {
        Some(rest) => format!("_{rest}"),
        None => first,
    };
    std::iter::once(first).chain(parts).collect()
}

fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            character if is_misleading(character) => '_',
            character => character,
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']);
    let cleaned = shorten(cleaned);

    let stem = cleaned.split('.').next().unwrap_or_default().trim_end();
    if cleaned.is_empty() {
        FALLBACK_NAME.to_owned()
    } else if RESERVED_NAMES
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
    {
        format!("_{cleaned}")
    } else {
        cleaned
    }
}

/// Cuts a long name but keeps its extension.
fn shorten(name: &str) -> String {
    if name.len() <= MAX_NAME_BYTES {
        return name.to_owned();
    }

    let extension = Path::new(name)
        .extension()
        .and_then(OsStr::to_str)
        .filter(|extension| extension.len() <= 16)
        .map(|extension| format!(".{extension}"))
        .unwrap_or_default();
    let mut end = MAX_NAME_BYTES - extension.len();
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{extension}", &name[..end])
}

fn numbered(path: &Path, number: u32) -> PathBuf {
    if number == 0 {
        return path.to_path_buf();
    }

    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = match path.extension() {
        Some(extension) => format!("{stem} ({number}).{}", extension.to_string_lossy()),
        None => format!("{stem} ({number})"),
    };
    path.with_file_name(name)
}

fn create_dir(path: &Path) -> Result<(), StorageError> {
    fs::create_dir_all(path).map_err(|source| StorageError::File {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save(store: &FileStore, name: &str, content: &str) -> PathBuf {
        let file = store.begin(name).unwrap();
        fs::write(file.path(), content).unwrap();
        file.finish().unwrap()
    }

    #[test]
    fn unsafe_names_stay_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("inbox");
        let store = FileStore::new(&root);

        for name in [
            "../x",
            "../../../../etc/x",
            "/etc/x",
            "..\\..\\x",
            "C:\\Windows\\x",
            "a/../../x",
        ] {
            let path = save(&store, name, "data");
            assert!(path.starts_with(&root), "{name} was saved to {path:?}");
            assert!(
                !path.components().any(|part| part.as_os_str() == ".."),
                "{name} kept a parent folder in {path:?}"
            );
        }
        assert!(!dir.path().join("x").exists());
    }

    #[test]
    fn cleans_names_that_some_systems_do_not_allow() {
        for (name, expected) in [
            ("", "file"),
            ("..", "file"),
            ("photo.jpg", "photo.jpg"),
            (".bashrc", "_bashrc"),
            (".config/autostart/a.desktop", "_config/autostart/a.desktop"),
            ("project/.gitignore", "project/.gitignore"),
            ("a:b?.txt", "a_b_.txt"),
            ("line\nbreak", "line_break"),
            ("photo\u{202e}gpj.exe", "photo_gpj.exe"),
            ("trailing. ", "trailing"),
            ("con.txt", "_con.txt"),
            ("NUL", "_NUL"),
            ("contact.txt", "contact.txt"),
            ("foto liburan é.png", "foto liburan é.png"),
        ] {
            assert_eq!(safe_path(name), PathBuf::from(expected), "for {name:?}");
        }
    }

    #[test]
    fn keeps_folders_from_the_sender() {
        assert_eq!(
            safe_path("trip/day 1/photo.jpg"),
            ["trip", "day 1", "photo.jpg"].iter().collect::<PathBuf>()
        );
    }

    #[test]
    fn shortens_long_names_and_keeps_the_extension() {
        let name = format!("{}.jpg", "é".repeat(300));

        let path = safe_path(&name);

        let short = path.to_str().unwrap();
        assert!(short.len() <= MAX_NAME_BYTES);
        assert!(short.ends_with(".jpg"));
    }

    #[test]
    fn never_overwrites_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());

        let first = save(&store, "photo.jpg", "one");
        let second = save(&store, "photo.jpg", "two");
        let third = save(&store, "photo.jpg", "three");

        assert_eq!(first, dir.path().join("photo.jpg"));
        assert_eq!(second, dir.path().join("photo (1).jpg"));
        assert_eq!(third, dir.path().join("photo (2).jpg"));
        assert_eq!(fs::read_to_string(first).unwrap(), "one");
        assert_eq!(fs::read_to_string(second).unwrap(), "two");
    }

    #[test]
    fn removes_a_file_that_was_not_finished() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());

        let file = store.begin("photo.jpg").unwrap();
        fs::write(file.path(), "half").unwrap();
        drop(file);

        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn refuses_a_transfer_that_does_not_fit() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());

        store.check_space(1).unwrap();
        let result = store.check_space(u64::MAX);

        assert!(matches!(result, Err(StorageError::NotEnoughSpace { .. })));
    }

    #[cfg(unix)]
    #[test]
    fn other_programs_can_read_received_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path());

        let received = save(&store, "photo.jpg", "data");
        let normal = dir.path().join("normal");
        fs::write(&normal, "data").unwrap();

        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&received), mode(&normal));
    }
}
