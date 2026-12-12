use ed25519_dalek::pkcs8::EncodePrivateKey;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use rcgen::{CertificateParams, DnType, KeyPair, SanType};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use synkro_core::{DeviceId, Result, SynkroError};
use x509_parser::prelude::*;
use zeroize::Zeroizing;

/// OID for Ed25519 (`1.3.101.112`).
const ED25519_OID: &str = "1.3.101.112";

/// Cryptographic identity of a local SYNKRO node.
#[derive(Clone)]
pub struct DeviceIdentity {
    signing_key: SigningKey,
    device_id: DeviceId,
}

impl std::fmt::Debug for DeviceIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceIdentity")
            .field("device_id", &self.device_id)
            .finish_non_exhaustive()
    }
}

impl DeviceIdentity {
    /// Generates a new random Ed25519 device identity.
    pub fn generate() -> Self {
        let signing_key = SigningKey::generate(&mut OsRng);
        let pub_bytes = signing_key.verifying_key().to_bytes();
        let device_id = derive_device_id_from_ed25519(&pub_bytes)
            .expect("valid 32-byte verifying key always derives DeviceId");
        Self {
            signing_key,
            device_id,
        }
    }

    /// Reconstructs a `DeviceIdentity` from raw 32-byte Ed25519 secret seed.
    pub fn from_secret_bytes(secret: &[u8; 32]) -> Result<Self> {
        let signing_key = SigningKey::from_bytes(secret);
        let pub_bytes = signing_key.verifying_key().to_bytes();
        let device_id = derive_device_id_from_ed25519(&pub_bytes)?;
        Ok(Self {
            signing_key,
            device_id,
        })
    }

    pub fn device_id(&self) -> &DeviceId {
        &self.device_id
    }

    pub fn public_key_bytes(&self) -> [u8; 32] {
        self.signing_key.verifying_key().to_bytes()
    }

    pub fn secret_bytes(&self) -> Zeroizing<[u8; 32]> {
        Zeroizing::new(self.signing_key.to_bytes())
    }

    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.signing_key.sign(message).to_bytes()
    }

    /// Generates a self-signed Ed25519 X.509 certificate (DER) and PKCS#8 private key (DER)
    /// for use with `rustls` / `quinn` mTLS.
    pub fn generate_self_signed_cert(&self) -> Result<(Vec<u8>, Zeroizing<Vec<u8>>)> {
        let pkcs8_der = self
            .signing_key
            .to_pkcs8_der()
            .map_err(|e| SynkroError::Identity(format!("pkcs8 encode failed: {e}")))?;
        let key_bytes = Zeroizing::new(pkcs8_der.as_bytes().to_vec());

        let key_pair = KeyPair::try_from(key_bytes.as_slice())
            .map_err(|e| SynkroError::Identity(format!("rcgen keypair failed: {e}")))?;

        let mut params = CertificateParams::default();
        params
            .distinguished_name
            .push(DnType::CommonName, self.device_id.as_str());
        params.subject_alt_names = vec![SanType::DnsName(
            format!("{}.synkro.local", self.device_id.short())
                .try_into()
                .map_err(|e| SynkroError::Identity(format!("invalid SAN: {e}")))?,
        )];

        let cert = params
            .self_signed(&key_pair)
            .map_err(|e| SynkroError::Identity(format!("self-signed cert failed: {e}")))?;

        Ok((cert.der().to_vec(), key_bytes))
    }
}

/// Derives a `DeviceId` from a 32-byte Ed25519 public key (`hex(SHA-256(pk))`).
pub fn derive_device_id_from_ed25519(public_key: &[u8]) -> Result<DeviceId> {
    let pk_arr: [u8; 32] = public_key.try_into().map_err(|_| {
        SynkroError::Identity(format!(
            "invalid Ed25519 public key length: expected 32, got {}",
            public_key.len()
        ))
    })?;
    // Validate that the bytes form a valid Ed25519 point.
    VerifyingKey::from_bytes(&pk_arr)
        .map_err(|e| SynkroError::Identity(format!("invalid Ed25519 public key: {e}")))?;

    let digest = Sha256::digest(pk_arr);
    Ok(DeviceId::from_sha256_hex_unchecked(hex::encode(digest)))
}

/// Verifies an Ed25519 signature given a 32-byte public key.
pub fn verify_ed25519_signature(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<()> {
    let pk_arr: [u8; 32] = public_key
        .try_into()
        .map_err(|_| SynkroError::Security("invalid Ed25519 public key length".into()))?;
    let sig_arr: [u8; 64] = signature
        .try_into()
        .map_err(|_| SynkroError::Security("invalid Ed25519 signature length".into()))?;

    let verifying_key = VerifyingKey::from_bytes(&pk_arr)
        .map_err(|e| SynkroError::Security(format!("invalid Ed25519 public key: {e}")))?;
    let sig = Signature::from_bytes(&sig_arr);

    verifying_key
        .verify(message, &sig)
        .map_err(|e| SynkroError::Security(format!("signature verification failed: {e}")))
}

/// Extracts the 32-byte Ed25519 public key and derived `DeviceId` from a DER-encoded X.509 certificate.
pub fn extract_identity_from_cert(cert_der: &[u8]) -> Result<(DeviceId, [u8; 32])> {
    let (_, cert) = X509Certificate::from_der(cert_der)
        .map_err(|e| SynkroError::Security(format!("invalid X.509 certificate: {e}")))?;

    let spki = &cert.tbs_certificate.subject_pki;
    let oid = spki.algorithm.algorithm.to_id_string();
    if oid != ED25519_OID {
        return Err(SynkroError::Security(format!(
            "unsupported certificate key algorithm OID {oid}; expected Ed25519 ({ED25519_OID})"
        )));
    }

    let pk_bytes = spki.subject_public_key.data.as_ref();
    let pk_arr: [u8; 32] = pk_bytes.try_into().map_err(|_| {
        SynkroError::Security(format!(
            "unexpected Ed25519 public key size in cert: {}",
            pk_bytes.len()
        ))
    })?;

    let device_id = derive_device_id_from_ed25519(&pk_arr)?;
    Ok((device_id, pk_arr))
}

/// Protected key-storage abstraction (PRD Section 9.1).
pub trait KeyStore: Send + Sync {
    fn load_secret(&self) -> Result<Option<Zeroizing<[u8; 32]>>>;
    fn save_secret(&self, secret: &[u8; 32]) -> Result<()>;
    fn delete_secret(&self) -> Result<()>;

    fn load_or_create_identity(&self) -> Result<DeviceIdentity> {
        if let Some(secret) = self.load_secret()? {
            DeviceIdentity::from_secret_bytes(&secret)
        } else {
            let identity = DeviceIdentity::generate();
            self.save_secret(&identity.secret_bytes())?;
            Ok(identity)
        }
    }
}

/// In-memory `KeyStore` for unit and integration tests.
#[derive(Default)]
pub struct MemoryKeyStore {
    secret: Mutex<Option<Zeroizing<[u8; 32]>>>,
}

impl KeyStore for MemoryKeyStore {
    fn load_secret(&self) -> Result<Option<Zeroizing<[u8; 32]>>> {
        let guard = self
            .secret
            .lock()
            .map_err(|_| SynkroError::Identity("keystore lock poisoned".into()))?;
        Ok(guard.clone())
    }

    fn save_secret(&self, secret: &[u8; 32]) -> Result<()> {
        let mut guard = self
            .secret
            .lock()
            .map_err(|_| SynkroError::Identity("keystore lock poisoned".into()))?;
        *guard = Some(Zeroizing::new(*secret));
        Ok(())
    }

    fn delete_secret(&self) -> Result<()> {
        let mut guard = self
            .secret
            .lock()
            .map_err(|_| SynkroError::Identity("keystore lock poisoned".into()))?;
        *guard = None;
        Ok(())
    }
}

/// File-backed protected `KeyStore` enforcing `0700` directory and `0600` file permissions on Unix.
/// Serves as the safe fallback when an OS desktop keyring is unavailable (e.g., headless/CI).
pub struct ProtectedFileKeyStore {
    path: PathBuf,
}

impl ProtectedFileKeyStore {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl KeyStore for ProtectedFileKeyStore {
    fn load_secret(&self) -> Result<Option<Zeroizing<[u8; 32]>>> {
        if !self.path.exists() {
            return Ok(None);
        }
        let raw = Zeroizing::new(
            fs::read(&self.path)
                .map_err(|e| SynkroError::Identity(format!("failed to read keystore: {e}")))?,
        );
        if raw.len() != 32 {
            return Err(SynkroError::Identity(format!(
                "corrupted keystore file: expected 32 bytes, got {}",
                raw.len()
            )));
        }
        let mut arr = Zeroizing::new([0u8; 32]);
        arr.copy_from_slice(&raw);
        Ok(Some(arr))
    }

    fn save_secret(&self, secret: &[u8; 32]) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| SynkroError::Identity(format!("failed to create key dir: {e}")))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).map_err(|e| {
                    SynkroError::Identity(format!("failed to set key dir permissions: {e}"))
                })?;
            }
        }

        fs::write(&self.path, secret)
            .map_err(|e| SynkroError::Identity(format!("failed to write keystore: {e}")))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600)).map_err(|e| {
                SynkroError::Identity(format!("failed to set key file permissions: {e}"))
            })?;
        }

        Ok(())
    }

    fn delete_secret(&self) -> Result<()> {
        if self.path.exists() {
            fs::remove_file(&self.path)
                .map_err(|e| SynkroError::Identity(format!("failed to delete keystore: {e}")))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_generation_and_cert_extraction() {
        let id = DeviceIdentity::generate();
        let (cert_der, _key_der) = id.generate_self_signed_cert().expect("cert");
        let (extracted_id, extracted_pk) = extract_identity_from_cert(&cert_der).expect("extract");

        assert_eq!(extracted_id, *id.device_id());
        assert_eq!(extracted_pk, id.public_key_bytes());
    }

    #[test]
    fn signature_round_trip() {
        let id = DeviceIdentity::generate();
        let msg = b"synkro-pairing-transcript";
        let sig = id.sign(msg);
        verify_ed25519_signature(&id.public_key_bytes(), msg, &sig).expect("valid signature");
        assert!(verify_ed25519_signature(&id.public_key_bytes(), b"tampered", &sig).is_err());
    }

    #[test]
    fn protected_file_keystore_round_trip() {
        let dir = std::env::temp_dir().join(format!("synkro-ks-test-{}", rand::random::<u64>()));
        let ks = ProtectedFileKeyStore::new(dir.join("identity.key"));

        let id1 = ks.load_or_create_identity().expect("create");
        let id2 = ks.load_or_create_identity().expect("load");
        assert_eq!(id1.device_id(), id2.device_id());
        assert_eq!(id1.public_key_bytes(), id2.public_key_bytes());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(ks.path()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        ks.delete_secret().expect("delete");
        let _ = fs::remove_dir_all(&dir);
    }
}
