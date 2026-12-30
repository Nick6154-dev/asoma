//! The certificate for HTTPS, which Safari requires to capture the screen.
//!
//! No authority certifies private addresses, so the certificate is signed by
//! itself and Safari asks the user to accept it. It is kept between runs so
//! that the question does not come back every time.

use std::fs::File;
use std::io::{self, Read};
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rcgen::{CertificateParams, DnType, ExtendedKeyUsagePurpose, KeyPair, SanType};
use serde::{Deserialize, Serialize};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;
use tokio_rustls::rustls::{self, ServerConfig};
use tracing::{info, warn};

const FILE_NAME: &str = "web.key";
const MAX_FILE_BYTES: u64 = 16 * 1024;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Apple devices reject certificates valid for more than 398 days.
const VALIDITY: Duration = Duration::from_secs(DAY.as_secs() * 397);
/// Renewed early, so it does not expire while the program is open.
const RENEW_AFTER: Duration = Duration::from_secs(DAY.as_secs() * 330);

#[derive(Debug, thiserror::Error)]
pub enum TlsError {
    #[error("cannot create the certificate: {0}")]
    Create(#[from] rcgen::Error),
    #[error("cannot use the certificate: {0}")]
    Use(#[from] rustls::Error),
}

#[derive(Serialize, Deserialize)]
struct Stored {
    address: Ipv4Addr,
    /// Seconds since 1970.
    created: u64,
    certificate: Vec<u8>,
    key: Vec<u8>,
}

/// Ready to accept encrypted connections.
#[derive(Clone)]
pub struct Tls(pub(crate) TlsAcceptor);

impl std::fmt::Debug for Tls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tls")
    }
}

impl Tls {
    /// Loads the certificate kept beside the settings, or creates it.
    pub fn load_or_create(settings: Option<&Path>, address: Ipv4Addr) -> Result<Self, TlsError> {
        let path = settings.map(|path| path.with_file_name(FILE_NAME));
        let stored = match path.as_deref().map(load) {
            Some(Ok(stored)) => Some(stored),
            Some(Err(error)) if error.kind() != io::ErrorKind::NotFound => {
                warn!(%error, "the stored certificate is unusable; creating a new one");
                None
            }
            _ => None,
        };
        if let Some(stored) = stored.filter(|stored| stored.is_current(address)) {
            return stored.into_tls();
        }

        let created = Stored::create(address)?;
        if let Some(path) = path {
            match save(&created, &path) {
                Ok(()) => info!(path = %path.display(), "certificate created"),
                Err(error) => warn!(%error, "the certificate will change at the next start"),
            }
        }
        created.into_tls()
    }
}

impl Stored {
    fn create(address: Ipv4Addr) -> Result<Self, rcgen::Error> {
        let now = SystemTime::now();
        let mut params = CertificateParams::default();
        params.distinguished_name.push(DnType::CommonName, "Asoma");
        params.subject_alt_names = vec![SanType::IpAddress(address.into())];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        // A day of margin for an iPad whose clock is behind.
        params.not_before = (now - DAY).into();
        params.not_after = (now - DAY + VALIDITY).into();
        let key = KeyPair::generate()?;
        let certificate = params.self_signed(&key)?;
        Ok(Self {
            address,
            created: seconds(now),
            certificate: certificate.der().to_vec(),
            key: key.serialize_der(),
        })
    }

    fn is_current(&self, address: Ipv4Addr) -> bool {
        let age = seconds(SystemTime::now()).checked_sub(self.created);
        self.address == address && age.is_some_and(|age| age < RENEW_AFTER.as_secs())
    }

    fn into_tls(self) -> Result<Tls, TlsError> {
        #[expect(
            deprecated,
            reason = "only the negotiation, on the local network, uses this encryption, and the \
                      alternative needs CMake and a larger executable"
        )]
        let provider = Arc::new(ring::default_provider());
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(
                vec![self.certificate.into()],
                PrivatePkcs8KeyDer::from(self.key).into(),
            )?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Tls(TlsAcceptor::from(Arc::new(config))))
    }
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn load(path: &Path) -> io::Result<Stored> {
    let mut protected = Vec::new();
    File::open(path)?
        .take(MAX_FILE_BYTES)
        .read_to_end(&mut protected)?;
    let text = mirror_platform::unprotect(&protected)?;
    toml::from_slice(&text).map_err(io::Error::other)
}

fn save(stored: &Stored, path: &Path) -> io::Result<()> {
    let text = toml::to_string(stored).map_err(io::Error::other)?;
    let protected = mirror_platform::protect(text.as_bytes())?;
    mirror_config::write_atomically(path, &protected)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::fs;

    const ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 7);

    #[test]
    fn is_reused_until_the_address_changes() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("config.toml");
        let file = dir.path().join(FILE_NAME);

        Tls::load_or_create(Some(&settings), ADDRESS).unwrap();
        let first = fs::read(&file).unwrap();
        assert!((first.len() as u64) < MAX_FILE_BYTES);
        Tls::load_or_create(Some(&settings), ADDRESS).unwrap();
        assert_eq!(fs::read(&file).unwrap(), first);

        Tls::load_or_create(Some(&settings), Ipv4Addr::LOCALHOST).unwrap();
        assert_eq!(load(&file).unwrap().address, Ipv4Addr::LOCALHOST);
    }

    #[test]
    fn a_damaged_or_old_certificate_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("config.toml");
        let file = dir.path().join(FILE_NAME);
        fs::write(&file, "damaged").unwrap();
        Tls::load_or_create(Some(&settings), ADDRESS).unwrap();

        let mut old = load(&file).unwrap();
        old.created -= RENEW_AFTER.as_secs();
        save(&old, &file).unwrap();
        Tls::load_or_create(Some(&settings), ADDRESS).unwrap();
        assert!(load(&file).unwrap().is_current(ADDRESS));
    }
}
