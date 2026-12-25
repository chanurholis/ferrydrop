//! The certificate that identifies this device to others.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use rsa::{RsaPrivateKey, pkcs8::EncodePrivateKey, rand_core::OsRng};
use rustls_pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const FILE_NAME: &str = "identity.toml";
const KEY_BITS: usize = 2048;

/// Why the device identity could not be loaded or created.
#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    /// The identity file could not be read or written.
    #[error("cannot access the identity file {path}")]
    File {
        /// The file that failed.
        path: PathBuf,
        /// The reason.
        source: io::Error,
    },
    /// The identity file exists but its content is not usable.
    #[error("the identity file {0} is damaged; delete it to create a new identity")]
    Damaged(PathBuf),
    /// A new key or certificate could not be created.
    #[error("cannot create a device identity: {0}")]
    Create(String),
}

/// The private key and certificate of this device.
#[derive(Clone)]
pub struct Identity {
    certificate_pem: String,
    private_key_pem: String,
    fingerprint: String,
}

#[derive(Serialize, Deserialize)]
struct StoredIdentity {
    certificate: String,
    private_key: String,
}

impl Identity {
    /// Loads the identity from `dir`, or creates and saves one if there is none.
    pub fn load_or_create(dir: &Path) -> Result<Self, IdentityError> {
        let path = dir.join(FILE_NAME);
        let file_error = |source| IdentityError::File {
            path: path.clone(),
            source,
        };

        match fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text).ok_or_else(|| IdentityError::Damaged(path.clone())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let identity = Self::create()?;
                fs::create_dir_all(dir).map_err(file_error)?;
                identity.save(&path).map_err(file_error)?;
                Ok(identity)
            }
            Err(error) => Err(file_error(error)),
        }
    }

    /// The certificate in PEM format.
    pub fn certificate_pem(&self) -> &str {
        &self.certificate_pem
    }

    /// The private key in PEM format. Never log or send it.
    pub fn private_key_pem(&self) -> &str {
        &self.private_key_pem
    }

    /// The SHA-256 hash of the certificate, as uppercase hex. Other devices know this device by it.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    // Uses RSA because older LocalSend versions create the same kind of certificate, which makes it
    // the safest choice for working with every version.
    fn create() -> Result<Self, IdentityError> {
        let failed = |error: &dyn std::fmt::Display| IdentityError::Create(error.to_string());

        let key = RsaPrivateKey::new(&mut OsRng, KEY_BITS).map_err(|error| failed(&error))?;
        let key = key.to_pkcs8_der().map_err(|error| failed(&error))?;
        let key = rcgen::KeyPair::try_from(key.as_bytes()).map_err(|error| failed(&error))?;

        let mut params = rcgen::CertificateParams::default();
        params.distinguished_name = rcgen::DistinguishedName::new();
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "FerryDrop");
        let certificate = params.self_signed(&key).map_err(|error| failed(&error))?;

        Ok(Self {
            fingerprint: fingerprint(certificate.der()),
            certificate_pem: certificate.pem(),
            private_key_pem: key.serialize_pem(),
        })
    }

    fn parse(text: &str) -> Option<Self> {
        let stored: StoredIdentity = toml::from_str(text).ok()?;
        let certificate = CertificateDer::from_pem_slice(stored.certificate.as_bytes()).ok()?;
        PrivateKeyDer::from_pem_slice(stored.private_key.as_bytes()).ok()?;

        Some(Self {
            fingerprint: fingerprint(&certificate),
            certificate_pem: stored.certificate,
            private_key_pem: stored.private_key,
        })
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string(&StoredIdentity {
            certificate: self.certificate_pem.clone(),
            private_key: self.private_key_pem.clone(),
        })
        .map_err(io::Error::other)?;

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(path)?.write_all(text.as_bytes())
    }
}

fn fingerprint(certificate: &[u8]) -> String {
    Sha256::digest(certificate)
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_same_identity_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();

        let first = Identity::load_or_create(dir.path()).unwrap();
        let second = Identity::load_or_create(dir.path()).unwrap();

        assert_eq!(first.fingerprint(), second.fingerprint());
        assert_eq!(first.private_key_pem(), second.private_key_pem());
        assert_eq!(first.fingerprint().len(), 64);
    }

    #[test]
    fn does_not_replace_a_damaged_identity() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE_NAME);
        fs::write(&path, "not an identity").unwrap();

        let result = Identity::load_or_create(dir.path());

        assert!(matches!(result, Err(IdentityError::Damaged(_))));
        assert_eq!(fs::read_to_string(&path).unwrap(), "not an identity");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_the_private_key() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();

        Identity::load_or_create(dir.path()).unwrap();

        let mode = fs::metadata(dir.path().join(FILE_NAME))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
