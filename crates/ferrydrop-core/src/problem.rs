//! Explains why something did not work, in a form that an interface can translate.

use std::{fmt, path::Path};

use serde::{Deserialize, Serialize};

use crate::{
    config_file::ConfigFileError, identity::IdentityError, incoming::IncomingError,
    outgoing::UnreadableError, storage::StorageError,
};

/// Why something did not work.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// The kind of problem. Programs can rely on it, and interfaces use it to find a translation.
    pub kind: ProblemKind,
    /// What the problem is about, such as the name of a file. Often empty.
    pub detail: String,
    /// The explanation in English.
    pub message: String,
}

/// The kinds of problems that a user can meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    /// The other device did not accept the PIN.
    WrongPin,
    /// The other device asks for a PIN.
    PinNeeded,
    /// The other device receives something else.
    Busy,
    /// The other device wants to wait after too many attempts.
    TooManyAttempts,
    /// The other device answered with an error. The detail is its number.
    BadAnswer,
    /// The other device cannot be reached.
    Unreachable,
    /// The connection failed. The detail is the reason.
    ConnectionFailed,
    /// The other device stopped answering.
    Silent,
    /// Too many files were offered at once. The detail is the limit.
    TooManyFiles,
    /// The disk does not have enough space.
    DiskFull,
    /// A file cannot be saved. The detail is its name and the reason.
    CannotSave,
    /// A file cannot be read. The detail is its name and the reason.
    CannotRead,
    /// The sender sent more than announced.
    TooLong,
    /// The sender stopped before the file was complete.
    Incomplete,
    /// The file was damaged on the way.
    Damaged,
    /// The transfer was cancelled.
    Cancelled,
    /// The app is not ready yet.
    NotReady,
    /// This device is hidden.
    Hidden,
    /// The device needs a name.
    NameMissing,
    /// The port is outside of the allowed range.
    InvalidPort,
    /// The detail is not a folder.
    NotAFolder,
    /// The settings cannot be used. The detail is the file and the reason.
    BadSettings,
    /// The identity of this device cannot be used. The detail is the file and the reason.
    BadIdentity,
    /// The port cannot be used. The detail is its number and the reason.
    PortUnavailable,
    /// The detail is not an IP address.
    InvalidAddress,
    /// No device answered at the address in the detail.
    NoAnswer,
    /// The address in the detail belongs to this device.
    ThisDevice,
    /// The device is not nearby any more.
    DeviceGone,
    /// There is nothing to send.
    NothingToSend,
    /// This device is not connected to a local network.
    NoNetwork,
    /// The user does not allow the app to use the local network.
    NoNetworkPermission,
    /// Only web links can be opened.
    NotAWebLink,
    /// The system cannot open something. The detail is the reason.
    CannotOpen,
    /// Anything else. The detail is the explanation in English.
    Other,
}

impl Problem {
    /// Describes a problem. The message is in English.
    pub fn new(kind: ProblemKind, detail: impl fmt::Display, message: impl fmt::Display) -> Self {
        Self {
            kind,
            detail: detail.to_string(),
            message: message.to_string(),
        }
    }

    /// Describes a rare problem that has no translation.
    pub fn other(message: impl fmt::Display) -> Self {
        Self::new(ProblemKind::Other, &message, &message)
    }

    /// The other device stopped answering during a transfer.
    pub fn silent() -> Self {
        let message = "the other device stopped answering";
        Self::new(ProblemKind::Silent, "", message)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl From<&StorageError> for Problem {
    fn from(error: &StorageError) -> Self {
        match error {
            StorageError::NotEnoughSpace { .. } => Self::new(ProblemKind::DiskFull, "", error),
            StorageError::File { path, source } => {
                let detail = about(path, source);
                let message = format!("cannot save {detail}");
                Self::new(ProblemKind::CannotSave, detail, message)
            }
        }
    }
}

impl From<&IncomingError> for Problem {
    fn from(error: &IncomingError) -> Self {
        let kind = match error {
            IncomingError::Storage(error) => return error.into(),
            IncomingError::Write(source) => {
                return Self::new(ProblemKind::CannotSave, source, error);
            }
            IncomingError::TooLong => ProblemKind::TooLong,
            IncomingError::TooShort => ProblemKind::Incomplete,
            IncomingError::Damaged => ProblemKind::Damaged,
        };
        Self::new(kind, "", error)
    }
}

impl From<&UnreadableError> for Problem {
    fn from(error: &UnreadableError) -> Self {
        let detail = about(&error.path, &error.source);
        Self::new(ProblemKind::CannotRead, detail, error)
    }
}

impl From<&ConfigFileError> for Problem {
    fn from(error: &ConfigFileError) -> Self {
        let detail = match error {
            ConfigFileError::File { path, source } => about(path, source),
            ConfigFileError::Invalid { path, message } => about(path, message),
        };
        Self::new(ProblemKind::BadSettings, detail, error)
    }
}

impl From<&IdentityError> for Problem {
    fn from(error: &IdentityError) -> Self {
        let detail = match error {
            IdentityError::File { path, source } => about(path, source),
            IdentityError::Damaged(path) => path.display().to_string(),
            IdentityError::Create(reason) => reason.clone(),
        };
        Self::new(ProblemKind::BadIdentity, detail, error)
    }
}

fn about(path: &Path, reason: impl fmt::Display) -> String {
    format!("{}: {reason}", path.display())
}

#[cfg(test)]
mod tests {
    use std::{io, path::PathBuf};

    use super::*;

    #[test]
    fn names_the_file_and_the_reason() {
        let error = IncomingError::Storage(StorageError::File {
            path: PathBuf::from("photo.jpg"),
            source: io::Error::other("the disk is gone"),
        });

        let problem = Problem::from(&error);

        assert_eq!(problem.kind, ProblemKind::CannotSave);
        assert_eq!(problem.detail, "photo.jpg: the disk is gone");
        assert_eq!(problem.message, "cannot save photo.jpg: the disk is gone");
    }

    #[test]
    fn programs_can_read_the_kind() {
        let problem = Problem::silent();

        let json = serde_json::to_value(&problem).unwrap();

        assert_eq!(json["kind"], "silent");
        assert_eq!(json["message"], problem.message);
    }
}
