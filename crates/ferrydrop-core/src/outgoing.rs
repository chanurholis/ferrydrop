//! Finds the files that the user wants to send.

use std::{
    ffi::OsStr,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use walkdir::WalkDir;

/// A file on this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalFile {
    /// Where it is.
    pub path: PathBuf,
    /// The name for the other device. A file from a folder has a name such as `photos/a.jpg`.
    pub name: String,
    /// The size in bytes.
    pub size: u64,
}

/// A file or folder cannot be sent.
#[derive(Debug, thiserror::Error)]
#[error("cannot read {path}: {source}")]
pub struct UnreadableError {
    /// The file or folder.
    pub path: PathBuf,
    /// The reason.
    pub source: io::Error,
}

/// Lists the files in `paths`, including all files inside of folders.
///
/// Links inside of folders are left out, because they can lead to files that the user does not
/// expect to send. Empty folders are left out too.
pub fn collect(paths: Vec<PathBuf>) -> Result<Vec<LocalFile>, UnreadableError> {
    let mut files = Vec::new();
    for path in paths {
        // This follows links, because the user chose this path.
        let metadata = fs::metadata(&path).map_err(|source| unreadable(&path, source))?;
        if metadata.is_dir() {
            collect_folder(&path, &mut files)?;
        } else {
            files.push(file(&path, name(&path), &metadata)?);
        }
    }
    Ok(files)
}

fn collect_folder(folder: &Path, files: &mut Vec<LocalFile>) -> Result<(), UnreadableError> {
    let root = name(folder);
    for entry in WalkDir::new(folder).sort_by_file_name() {
        let entry = entry.map_err(|error| {
            let path = error.path().unwrap_or(folder).to_owned();
            unreadable(&path, error.into())
        })?;
        if !entry.file_type().is_file() {
            continue;
        }

        let metadata = entry
            .metadata()
            .map_err(|error| unreadable(entry.path(), error.into()))?;
        let inside = entry.path().strip_prefix(folder).unwrap_or(entry.path());
        let parts = inside.iter().map(OsStr::to_string_lossy);
        let name = std::iter::once(root.as_str().into())
            .chain(parts)
            .collect::<Vec<_>>()
            .join("/");
        files.push(file(entry.path(), name, &metadata)?);
    }
    Ok(())
}

fn file(path: &Path, name: String, metadata: &fs::Metadata) -> Result<LocalFile, UnreadableError> {
    if !metadata.is_file() {
        return Err(unreadable(path, io::Error::other("it is not a file")));
    }
    // Finds missing permissions now, instead of in the middle of the transfer.
    File::open(path).map_err(|source| unreadable(path, source))?;
    Ok(LocalFile {
        path: path.to_owned(),
        name,
        size: metadata.len(),
    })
}

/// The last part of a path. A path such as `..` first has to be resolved.
fn name(path: &Path) -> String {
    let resolved = match path.file_name() {
        Some(_) => None,
        None => path.canonicalize().ok(),
    };
    resolved
        .as_deref()
        .unwrap_or(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "files".to_owned())
}

fn unreadable(path: &Path, source: io::Error) -> UnreadableError {
    UnreadableError {
        path: path.to_owned(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_structure_of_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let photos = dir.path().join("photos");
        fs::create_dir_all(photos.join("2026/empty")).unwrap();
        fs::write(photos.join("b.jpg"), "bb").unwrap();
        fs::write(photos.join("2026/a.jpg"), "a").unwrap();
        fs::write(dir.path().join("note.txt"), "note").unwrap();

        let files = collect(vec![photos.clone(), dir.path().join("note.txt")]).unwrap();

        let found: Vec<(&str, u64)> = files
            .iter()
            .map(|file| (file.name.as_str(), file.size))
            .collect();
        assert_eq!(
            found,
            [
                ("photos/2026/a.jpg", 1),
                ("photos/b.jpg", 2),
                ("note.txt", 4)
            ]
        );
        assert_eq!(files[0].path, photos.join("2026").join("a.jpg"));
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_links_inside_of_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();
        fs::write(dir.path().join("secret.txt"), "secret").unwrap();
        std::os::unix::fs::symlink("../secret.txt", folder.join("link.txt")).unwrap();

        assert_eq!(collect(vec![folder.clone()]).unwrap(), []);
        assert_eq!(collect(vec![folder.join("link.txt")]).unwrap().len(), 1);
    }

    #[test]
    fn names_the_path_that_cannot_be_read() {
        let error = collect(vec![PathBuf::from("missing")]).unwrap_err();

        assert_eq!(error.path, Path::new("missing"));
    }
}
