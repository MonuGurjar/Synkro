use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    CertificateError, DigitallySignedStruct, DistinguishedName, Error as TlsError, SignatureScheme,
};
use std::sync::{Arc, Once};
use std::time::Duration;
use synkro_core::{DeviceId, Result, SynkroError};
use synkro_identity::{extract_identity_from_cert, DeviceIdentity};
use synkro_security::SecurityManager;

static CRYPTO_INIT: Once = Once::new();

#[allow(deprecated)]
fn crypto_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

pub fn ensure_rustls_crypto_provider() {
    CRYPTO_INIT.call_once(|| {
        let _ = crypto_provider().install_default();
    });
}

fn verify_peer_cert_against_policy(
    end_entity: &CertificateDer<'_>,
    expected_device_id: Option<&DeviceId>,
    security: &SecurityManager,
    allow_untrusted_for_pairing: bool,
) -> std::result::Result<(), TlsError> {
    let (device_id, pk) = extract_identity_from_cert(end_entity.as_ref())
        .map_err(|_| TlsError::InvalidCertificate(CertificateError::BadEncoding))?;

    if let Some(expected) = expected_device_id {
        if &device_id != expected {
            return Err(TlsError::InvalidCertificate(
                CertificateError::NotValidForName,
            ));
        }
    }

    match security.check_peer_trust(&device_id, &pk) {
        Ok(true) => Ok(()),
        Ok(false) => {
            if allow_untrusted_for_pairing {
                Ok(())
            } else {
                Err(TlsError::InvalidCertificate(
                    CertificateError::UnknownIssuer,
                ))
            }
        }
        Err(SynkroError::Revoked(_)) => {
            Err(TlsError::InvalidCertificate(CertificateError::Revoked))
        }
        Err(_) => Err(TlsError::InvalidCertificate(CertificateError::BadSignature)),
    }
}

/// Custom `rustls` client certificate verifier enforcing Ed25519 `DeviceId` pinning & revocation.
#[derive(Debug)]
struct SynkroClientCertVerifier {
    security: Arc<SecurityManager>,
    allow_untrusted_for_pairing: bool,
}

impl ClientCertVerifier for SynkroClientCertVerifier {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> std::result::Result<ClientCertVerified, TlsError> {
        verify_peer_cert_against_policy(
            end_entity,
            None,
            &self.security,
            self.allow_untrusted_for_pairing,
        )?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &crypto_provider().signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &crypto_provider().signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        crypto_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Custom `rustls` server certificate verifier enforcing Ed25519 `DeviceId` pinning & revocation.
#[derive(Debug)]
struct SynkroServerCertVerifier {
    security: Arc<SecurityManager>,
    expected_device_id: Option<DeviceId>,
    allow_untrusted_for_pairing: bool,
}

impl ServerCertVerifier for SynkroServerCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, TlsError> {
        verify_peer_cert_against_policy(
            end_entity,
            self.expected_device_id.as_ref(),
            &self.security,
            self.allow_untrusted_for_pairing,
        )?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &crypto_provider().signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &crypto_provider().signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        crypto_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub fn build_quinn_server_config(
    identity: &DeviceIdentity,
    security: Arc<SecurityManager>,
    allow_untrusted_for_pairing: bool,
) -> Result<quinn::ServerConfig> {
    ensure_rustls_crypto_provider();
    let (cert_der, key_der) = identity.generate_self_signed_cert()?;
    let cert_chain = vec![CertificateDer::from(cert_der)];
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der.to_vec()));

    let verifier = Arc::new(SynkroClientCertVerifier {
        security,
        allow_untrusted_for_pairing,
    });

    let mut tls_config = rustls::ServerConfig::builder_with_provider(Arc::new(crypto_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| SynkroError::Network(format!("rustls protocol version error: {e}")))?
        .with_client_cert_verifier(verifier)
        .with_single_cert(cert_chain, key)
        .map_err(|e| SynkroError::Network(format!("rustls server config error: {e}")))?;

    tls_config.alpn_protocols = vec![b"skp/1".to_vec()];

    let quic_tls = quinn::crypto::rustls::QuicServerConfig::try_from(tls_config)
        .map_err(|e| SynkroError::Network(format!("quinn server tls error: {e}")))?;
    let mut server_config = quinn::ServerConfig::with_crypto(Arc::new(quic_tls));
    let mut transport = quinn::TransportConfig::default();
    transport.keep_alive_interval(Some(Duration::from_secs(10)));
    if let Ok(idle) = quinn::IdleTimeout::try_from(Duration::from_secs(45)) {
        transport.max_idle_timeout(Some(idle));
    }
    server_config.transport_config(Arc::new(transport));
    Ok(server_config)
}

pub fn build_quinn_client_config(
    identity: &DeviceIdentity,
    security: Arc<SecurityManager>,
    expected_device_id: Option<DeviceId>,
    allow_untrusted_for_pairing: bool,
) -> Result<quinn::ClientConfig> {
    ensure_rustls_crypto_provider();
    let (cert_der, key_der) = identity.generate_self_signed_cert()?;
    let cert_chain = vec![CertificateDer::from(cert_der)];
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der.to_vec()));

    let verifier = Arc::new(SynkroServerCertVerifier {
        security,
        expected_device_id,
        allow_untrusted_for_pairing,
    });

    let mut tls_config = rustls::ClientConfig::builder_with_provider(Arc::new(crypto_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| SynkroError::Network(format!("rustls protocol version error: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(cert_chain, key)
        .map_err(|e| SynkroError::Network(format!("rustls client config error: {e}")))?;

    tls_config.alpn_protocols = vec![b"skp/1".to_vec()];

    let quic_tls = quinn::crypto::rustls::QuicClientConfig::try_from(tls_config)
        .map_err(|e| SynkroError::Network(format!("quinn client tls error: {e}")))?;
    let mut client_config = quinn::ClientConfig::new(Arc::new(quic_tls));
    let mut transport = quinn::TransportConfig::default();
    transport.keep_alive_interval(Some(Duration::from_secs(10)));
    if let Ok(idle) = quinn::IdleTimeout::try_from(Duration::from_secs(45)) {
        transport.max_idle_timeout(Some(idle));
    }
    client_config.transport_config(Arc::new(transport));
    Ok(client_config)
}

/// Extracts the mTLS-authenticated `DeviceId` from a `quinn::Connection`.
pub fn peer_device_id_from_connection(conn: &quinn::Connection) -> Result<DeviceId> {
    let identity = conn
        .peer_identity()
        .ok_or_else(|| SynkroError::Security("missing peer mTLS identity".into()))?;
    let certs = identity
        .downcast::<Vec<CertificateDer<'static>>>()
        .map_err(|_| SynkroError::Security("unexpected peer identity type".into()))?;
    let first = certs
        .first()
        .ok_or_else(|| SynkroError::Security("empty peer certificate chain".into()))?;
    let (device_id, _) = extract_identity_from_cert(first.as_ref())?;
    Ok(device_id)
}
