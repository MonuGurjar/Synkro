use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use synkro_core::{
    now_unix_millis, Capability, DeviceId, Platform, Result, SynkroError, TrustStatus,
};
use synkro_identity::{derive_device_id_from_ed25519, verify_ed25519_signature, DeviceIdentity};
use synkro_protocol::v1;
use synkro_storage::Storage;
use uuid::Uuid;

/// Default pairing session lifetime (2 minutes).
pub const DEFAULT_PAIRING_TTL_MS: u64 = 120_000;

/// Maximum tracked nonces in `ReplayGuard` to keep memory bounded.
const MAX_REPLAY_ENTRIES: usize = 10_000;

/// Replay and expiry protection for incoming SKP envelopes.
pub struct ReplayGuard {
    seen_nonces: Mutex<HashMap<(String, Vec<u8>), u64>>,
    seen_ids: Mutex<HashMap<String, u64>>,
}

impl Default for ReplayGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayGuard {
    pub fn new() -> Self {
        Self {
            seen_nonces: Mutex::new(HashMap::new()),
            seen_ids: Mutex::new(HashMap::new()),
        }
    }

    /// Validates envelope invariants, expiry, and uniqueness of `(source_device_id, nonce)` and `message_id`.
    pub fn check_and_record(&self, env: &v1::Envelope, now_ms: u64) -> Result<()> {
        synkro_protocol::validate_envelope(env, now_ms)?;

        let mut nonces = self
            .seen_nonces
            .lock()
            .map_err(|_| SynkroError::Security("replay guard lock poisoned".into()))?;
        let mut ids = self
            .seen_ids
            .lock()
            .map_err(|_| SynkroError::Security("replay guard lock poisoned".into()))?;

        if nonces.len() >= MAX_REPLAY_ENTRIES {
            nonces.retain(|_, exp| *exp > now_ms);
        }
        if ids.len() >= MAX_REPLAY_ENTRIES {
            ids.retain(|_, exp| *exp > now_ms);
        }

        let nonce_key = (env.source_device_id.clone(), env.nonce.clone());
        if nonces.contains_key(&nonce_key) || ids.contains_key(&env.message_id) {
            return Err(SynkroError::Security(
                "replay detected: duplicate nonce or message_id".into(),
            ));
        }

        if nonces.len() >= MAX_REPLAY_ENTRIES {
            return Err(SynkroError::Security(
                "replay guard capacity exceeded".into(),
            ));
        }

        nonces.insert(nonce_key, env.expires_at_ms);
        ids.insert(env.message_id.clone(), env.expires_at_ms);
        Ok(())
    }
}

/// Central trust & capability authorization policy backed by `Storage`.
pub struct SecurityManager {
    identity: Arc<DeviceIdentity>,
    storage: Arc<Storage>,
    replay_guard: ReplayGuard,
}

impl std::fmt::Debug for SecurityManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecurityManager")
            .field("device_id", self.identity.device_id())
            .finish_non_exhaustive()
    }
}

impl SecurityManager {
    pub fn new(identity: Arc<DeviceIdentity>, storage: Arc<Storage>) -> Self {
        Self {
            identity,
            storage,
            replay_guard: ReplayGuard::new(),
        }
    }

    pub fn identity(&self) -> &DeviceIdentity {
        &self.identity
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    pub fn validate_incoming_envelope(&self, env: &v1::Envelope, now_ms: u64) -> Result<()> {
        self.replay_guard.check_and_record(env, now_ms)
    }

    /// Checks whether a peer with `device_id` and presented Ed25519 `cert_public_key` is currently trusted.
    /// Returns `Err(SynkroError::Revoked)` if revoked, `Err(SynkroError::Security)` on key mismatch,
    /// `Ok(true)` if trusted, and `Ok(false)` if unknown/unpaired.
    pub fn check_peer_trust(
        &self,
        device_id: &DeviceId,
        cert_public_key: &[u8; 32],
    ) -> Result<bool> {
        let derived = derive_device_id_from_ed25519(cert_public_key)?;
        if &derived != device_id {
            return Err(SynkroError::Security(
                "certificate public key does not match DeviceId".into(),
            ));
        }

        match self.storage.get_trusted_device(device_id)? {
            Some(rec) => match rec.status {
                TrustStatus::Revoked => Err(SynkroError::Revoked(format!(
                    "device {} is revoked",
                    device_id.short()
                ))),
                TrustStatus::Trusted => {
                    if &rec.public_key != cert_public_key {
                        return Err(SynkroError::Security(format!(
                            "pinned public key mismatch for device {}",
                            device_id.short()
                        )));
                    }
                    Ok(true)
                }
                TrustStatus::Pending => Ok(false),
            },
            None => Ok(false),
        }
    }

    /// Returns `true` if `device_id` is explicitly revoked.
    pub fn is_revoked(&self, device_id: &DeviceId) -> Result<bool> {
        Ok(matches!(
            self.storage.get_trusted_device(device_id)?,
            Some(rec) if rec.status == TrustStatus::Revoked
        ))
    }

    /// Enforces that `device_id` is trusted (not revoked/unpaired) and holds `capability`.
    pub fn authorize(&self, device_id: &DeviceId, capability: Capability) -> Result<()> {
        let rec = self.storage.get_trusted_device(device_id)?.ok_or_else(|| {
            SynkroError::Unauthorized(format!("unpaired device {}", device_id.short()))
        })?;

        if rec.status == TrustStatus::Revoked {
            return Err(SynkroError::Revoked(format!(
                "revoked device {}",
                device_id.short()
            )));
        }
        if rec.status != TrustStatus::Trusted {
            return Err(SynkroError::Unauthorized(format!(
                "device {} is not trusted",
                device_id.short()
            )));
        }
        if !self.storage.has_capability(device_id, capability)? {
            return Err(SynkroError::Unauthorized(format!(
                "device {} lacks capability {}",
                device_id.short(),
                capability
            )));
        }
        Ok(())
    }

    pub fn revoke_device(&self, device_id: &DeviceId, reason: &str) -> Result<bool> {
        self.storage.revoke_device(device_id, reason)
    }
}

/// QR-code / out-of-band pairing verification payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QrPairingPayload {
    pub session_id: String,
    pub device_id: String,
    pub short_code: String,
    pub expires_at_ms: u64,
}

/// Deterministic 6-digit Short Authentication String (SAS) derived from both parties' public keys and nonces.
pub fn derive_short_code(
    session_id: &str,
    pk_a: &[u8; 32],
    nonce_a: &[u8],
    pk_b: &[u8; 32],
    nonce_b: &[u8],
) -> String {
    let (first_pk, second_pk, first_n, second_n) = if pk_a <= pk_b {
        (pk_a, pk_b, nonce_a, nonce_b)
    } else {
        (pk_b, pk_a, nonce_b, nonce_a)
    };

    let mut hasher = Sha256::new();
    hasher.update(b"synkro-sas-v1");
    hasher.update(session_id.as_bytes());
    hasher.update(first_pk);
    hasher.update(second_pk);
    hasher.update(first_n);
    hasher.update(second_n);
    let digest = hasher.finalize();

    let num = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{num:06}")
}

/// Canonical pairing transcript signed by both initiator and responder.
pub fn pairing_transcript(
    session_id: &str,
    initiator_pk: &[u8; 32],
    initiator_nonce: &[u8],
    responder_pk: &[u8; 32],
    responder_nonce: &[u8],
) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(b"synkro-pair-transcript-v1");
    hasher.update(session_id.as_bytes());
    hasher.update(initiator_pk);
    hasher.update(initiator_nonce);
    hasher.update(responder_pk);
    hasher.update(responder_nonce);
    hasher.finalize().to_vec()
}

#[derive(Debug, Clone)]
pub struct PendingPairingView {
    pub session_id: String,
    pub peer_device_id: DeviceId,
    pub peer_display_name: String,
    pub peer_platform: Platform,
    pub short_code: String,
    pub expires_at_ms: u64,
    pub verified_by_peer: bool,
}

#[derive(Debug, Clone)]
struct InitiatorSession {
    session_id: String,
    initiator_nonce: Vec<u8>,
    expires_at_ms: u64,
    responder_device_id: Option<DeviceId>,
    responder_display_name: Option<String>,
    responder_platform: Option<Platform>,
    responder_public_key: Option<[u8; 32]>,
    responder_nonce: Option<Vec<u8>>,
    short_code: Option<String>,
}

#[derive(Debug, Clone)]
struct ResponderSession {
    session_id: String,
    initiator_device_id: DeviceId,
    initiator_display_name: String,
    initiator_platform: Platform,
    initiator_public_key: [u8; 32],
    initiator_nonce: Vec<u8>,
    responder_nonce: Vec<u8>,
    requested_capabilities: Vec<Capability>,
    short_code: String,
    expires_at_ms: u64,
    peer_verified: bool,
}

/// Manages explicit pairing sessions (short-code / QR verification, expiration, and signatures).
pub struct PairingManager {
    local_name: String,
    local_platform: Platform,
    security: Arc<SecurityManager>,
    initiator_sessions: Mutex<HashMap<String, InitiatorSession>>,
    responder_sessions: Mutex<HashMap<String, ResponderSession>>,
    used_sessions: Mutex<HashSet<String>>,
}

impl PairingManager {
    pub fn new(
        local_name: impl Into<String>,
        local_platform: Platform,
        security: Arc<SecurityManager>,
    ) -> Self {
        Self {
            local_name: local_name.into(),
            local_platform,
            security,
            initiator_sessions: Mutex::new(HashMap::new()),
            responder_sessions: Mutex::new(HashMap::new()),
            used_sessions: Mutex::new(HashSet::new()),
        }
    }

    /// Initiator Step 1: Creates a `PairRequest` with a fresh session ID, nonce, and expiry.
    pub fn start_pairing(
        &self,
        requested_capabilities: Vec<Capability>,
        now_ms: u64,
    ) -> Result<v1::PairRequest> {
        let session_id = Uuid::new_v4().to_string();
        let mut nonce = vec![0u8; 32];
        rand::thread_rng().fill_bytes(&mut nonce);
        let expires_at_ms = now_ms + DEFAULT_PAIRING_TTL_MS;

        let req = v1::PairRequest {
            session_id: session_id.clone(),
            initiator_device_id: self.security.identity().device_id().as_str().to_string(),
            initiator_display_name: self.local_name.clone(),
            initiator_platform: self.local_platform.as_str().to_string(),
            initiator_public_key: self.security.identity().public_key_bytes().to_vec(),
            initiator_nonce: nonce.clone(),
            requested_capabilities: requested_capabilities
                .iter()
                .map(|c| c.as_str().to_string())
                .collect(),
            expires_at_ms,
        };

        let mut sessions = self
            .initiator_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        sessions.insert(
            session_id.clone(),
            InitiatorSession {
                session_id,
                initiator_nonce: nonce,
                expires_at_ms,
                responder_device_id: None,
                responder_display_name: None,
                responder_platform: None,
                responder_public_key: None,
                responder_nonce: None,
                short_code: None,
            },
        );
        Ok(req)
    }

    /// Responder Step 2: Validates `PairRequest` and produces `PairChallenge` + 6-digit `short_code`.
    pub fn handle_pair_request(
        &self,
        req: &v1::PairRequest,
        now_ms: u64,
    ) -> Result<(v1::PairChallenge, String)> {
        if now_ms > req.expires_at_ms {
            return Err(SynkroError::Pairing("pairing request expired".into()));
        }
        if req.initiator_nonce.len() < 16 {
            return Err(SynkroError::Pairing("initiator nonce too short".into()));
        }
        let init_id = DeviceId::parse(&req.initiator_device_id)?;
        let derived = derive_device_id_from_ed25519(&req.initiator_public_key)?;
        if derived != init_id {
            return Err(SynkroError::Security(
                "initiator public key does not match DeviceId".into(),
            ));
        }
        if self.security.is_revoked(&init_id)? {
            return Err(SynkroError::Revoked(format!(
                "revoked device {} cannot pair",
                init_id.short()
            )));
        }

        let used = self
            .used_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        if used.contains(&req.session_id) {
            return Err(SynkroError::Pairing("session_id already used".into()));
        }
        drop(used);

        let init_pk: [u8; 32] = req
            .initiator_public_key
            .as_slice()
            .try_into()
            .map_err(|_| SynkroError::Pairing("invalid initiator public key".into()))?;

        let mut responder_nonce = vec![0u8; 32];
        rand::thread_rng().fill_bytes(&mut responder_nonce);

        let resp_pk = self.security.identity().public_key_bytes();
        let short_code = derive_short_code(
            &req.session_id,
            &init_pk,
            &req.initiator_nonce,
            &resp_pk,
            &responder_nonce,
        );

        let mut req_caps = Vec::new();
        for c in &req.requested_capabilities {
            if let Ok(cap) = Capability::from_str(c) {
                req_caps.push(cap);
            }
        }
        if req_caps.is_empty() {
            req_caps = Capability::default_pairing_set();
        }

        let expires_at_ms = req.expires_at_ms.min(now_ms + DEFAULT_PAIRING_TTL_MS);
        let challenge = v1::PairChallenge {
            session_id: req.session_id.clone(),
            responder_device_id: self.security.identity().device_id().as_str().to_string(),
            responder_display_name: self.local_name.clone(),
            responder_platform: self.local_platform.as_str().to_string(),
            responder_public_key: resp_pk.to_vec(),
            responder_nonce: responder_nonce.clone(),
            expires_at_ms,
        };

        let mut sessions = self
            .responder_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        sessions.insert(
            req.session_id.clone(),
            ResponderSession {
                session_id: req.session_id.clone(),
                initiator_device_id: init_id,
                initiator_display_name: req.initiator_display_name.clone(),
                initiator_platform: Platform::from_str(&req.initiator_platform)?,
                initiator_public_key: init_pk,
                initiator_nonce: req.initiator_nonce.clone(),
                responder_nonce,
                requested_capabilities: req_caps,
                short_code: short_code.clone(),
                expires_at_ms,
                peer_verified: false,
            },
        );

        Ok((challenge, short_code))
    }

    /// Initiator Step 3: Handles `PairChallenge`, computes `short_code`, and signs transcript into `PairVerify`.
    pub fn handle_pair_challenge(
        &self,
        challenge: &v1::PairChallenge,
        now_ms: u64,
    ) -> Result<(v1::PairVerify, String)> {
        if now_ms > challenge.expires_at_ms {
            return Err(SynkroError::Pairing("pairing challenge expired".into()));
        }
        if challenge.responder_nonce.len() < 16 {
            return Err(SynkroError::Pairing("responder nonce too short".into()));
        }
        let resp_id = DeviceId::parse(&challenge.responder_device_id)?;
        let derived = derive_device_id_from_ed25519(&challenge.responder_public_key)?;
        if derived != resp_id {
            return Err(SynkroError::Security(
                "responder public key does not match DeviceId".into(),
            ));
        }
        if self.security.is_revoked(&resp_id)? {
            return Err(SynkroError::Revoked(format!(
                "revoked device {} cannot pair",
                resp_id.short()
            )));
        }

        let resp_pk: [u8; 32] = challenge
            .responder_public_key
            .as_slice()
            .try_into()
            .map_err(|_| SynkroError::Pairing("invalid responder public key".into()))?;

        let mut sessions = self
            .initiator_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        let sess = sessions
            .get_mut(&challenge.session_id)
            .ok_or_else(|| SynkroError::Pairing("unknown pairing session".into()))?;

        if now_ms > sess.expires_at_ms {
            return Err(SynkroError::Pairing("pairing session expired".into()));
        }

        let init_pk = self.security.identity().public_key_bytes();
        let short_code = derive_short_code(
            &sess.session_id,
            &init_pk,
            &sess.initiator_nonce,
            &resp_pk,
            &challenge.responder_nonce,
        );

        let transcript = pairing_transcript(
            &sess.session_id,
            &init_pk,
            &sess.initiator_nonce,
            &resp_pk,
            &challenge.responder_nonce,
        );
        let sig = self.security.identity().sign(&transcript);

        sess.responder_device_id = Some(resp_id);
        sess.responder_display_name = Some(challenge.responder_display_name.clone());
        sess.responder_platform = Some(Platform::from_str(&challenge.responder_platform)?);
        sess.responder_public_key = Some(resp_pk);
        sess.responder_nonce = Some(challenge.responder_nonce.clone());
        sess.short_code = Some(short_code.clone());

        let verify = v1::PairVerify {
            session_id: sess.session_id.clone(),
            initiator_device_id: self.security.identity().device_id().as_str().to_string(),
            transcript_signature: sig.to_vec(),
        };
        Ok((verify, short_code))
    }

    /// Responder Step 4: Verifies initiator's transcript signature and marks session ready for user approval.
    pub fn handle_pair_verify(
        &self,
        verify: &v1::PairVerify,
        now_ms: u64,
    ) -> Result<PendingPairingView> {
        let mut sessions = self
            .responder_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        let sess = sessions
            .get_mut(&verify.session_id)
            .ok_or_else(|| SynkroError::Pairing("unknown pairing session".into()))?;

        if now_ms > sess.expires_at_ms {
            return Err(SynkroError::Pairing("pairing session expired".into()));
        }
        if verify.initiator_device_id != sess.initiator_device_id.as_str() {
            return Err(SynkroError::Security(
                "initiator_device_id mismatch in PairVerify".into(),
            ));
        }

        let resp_pk = self.security.identity().public_key_bytes();
        let transcript = pairing_transcript(
            &sess.session_id,
            &sess.initiator_public_key,
            &sess.initiator_nonce,
            &resp_pk,
            &sess.responder_nonce,
        );
        verify_ed25519_signature(
            &sess.initiator_public_key,
            &transcript,
            &verify.transcript_signature,
        )?;
        sess.peer_verified = true;

        Ok(PendingPairingView {
            session_id: sess.session_id.clone(),
            peer_device_id: sess.initiator_device_id.clone(),
            peer_display_name: sess.initiator_display_name.clone(),
            peer_platform: sess.initiator_platform,
            short_code: sess.short_code.clone(),
            expires_at_ms: sess.expires_at_ms,
            verified_by_peer: true,
        })
    }

    /// Responder Step 5: Explicit user approval with short-code verification.
    pub fn approve_pairing(
        &self,
        session_id: &str,
        user_entered_code: &str,
        granted_capabilities: Option<Vec<Capability>>,
        now_ms: u64,
    ) -> Result<v1::PairResponse> {
        let mut sessions = self
            .responder_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        let sess = sessions
            .get(session_id)
            .ok_or_else(|| SynkroError::Pairing("unknown pairing session".into()))?
            .clone();

        if now_ms > sess.expires_at_ms {
            sessions.remove(session_id);
            return Err(SynkroError::Pairing("pairing session expired".into()));
        }
        if !sess.peer_verified {
            return Err(SynkroError::Pairing(
                "peer has not completed transcript verification".into(),
            ));
        }
        if user_entered_code.trim() != sess.short_code {
            return Err(SynkroError::Pairing(
                "verification short code mismatch".into(),
            ));
        }

        sessions.remove(session_id);
        self.used_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?
            .insert(session_id.to_string());

        let caps = granted_capabilities.unwrap_or_else(|| sess.requested_capabilities.clone());
        self.security.storage().save_trusted_device(
            &sess.initiator_device_id,
            &sess.initiator_display_name,
            sess.initiator_platform,
            &sess.initiator_public_key,
            &caps,
        )?;

        let resp_pk = self.security.identity().public_key_bytes();
        let transcript = pairing_transcript(
            &sess.session_id,
            &sess.initiator_public_key,
            &sess.initiator_nonce,
            &resp_pk,
            &sess.responder_nonce,
        );
        let sig = self.security.identity().sign(&transcript);

        Ok(v1::PairResponse {
            session_id: sess.session_id,
            accepted: true,
            responder_device_id: self.security.identity().device_id().as_str().to_string(),
            granted_capabilities: caps.iter().map(|c| c.as_str().to_string()).collect(),
            transcript_signature: sig.to_vec(),
            reason: String::new(),
        })
    }

    /// Responder rejects pairing explicitly.
    pub fn reject_pairing(&self, session_id: &str, reason: &str) -> Result<v1::PairResponse> {
        let mut sessions = self
            .responder_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        sessions.remove(session_id);
        Ok(v1::PairResponse {
            session_id: session_id.to_string(),
            accepted: false,
            responder_device_id: self.security.identity().device_id().as_str().to_string(),
            granted_capabilities: Vec::new(),
            transcript_signature: Vec::new(),
            reason: reason.to_string(),
        })
    }

    /// Initiator Step 6: Handles `PairResponse`, verifies responder signature, and persists trust.
    pub fn handle_pair_response(&self, resp: &v1::PairResponse, now_ms: u64) -> Result<DeviceId> {
        let mut sessions = self
            .initiator_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        let sess = sessions
            .remove(&resp.session_id)
            .ok_or_else(|| SynkroError::Pairing("unknown pairing session".into()))?;

        if now_ms > sess.expires_at_ms {
            return Err(SynkroError::Pairing("pairing session expired".into()));
        }
        if !resp.accepted {
            return Err(SynkroError::Pairing(format!(
                "pairing rejected by peer: {}",
                resp.reason
            )));
        }

        let resp_id = sess
            .responder_device_id
            .ok_or_else(|| SynkroError::Pairing("missing responder identity".into()))?;
        let resp_pk = sess
            .responder_public_key
            .ok_or_else(|| SynkroError::Pairing("missing responder public key".into()))?;
        let resp_nonce = sess
            .responder_nonce
            .ok_or_else(|| SynkroError::Pairing("missing responder nonce".into()))?;

        if resp.responder_device_id != resp_id.as_str() {
            return Err(SynkroError::Security(
                "responder_device_id mismatch in PairResponse".into(),
            ));
        }

        let init_pk = self.security.identity().public_key_bytes();
        let transcript = pairing_transcript(
            &sess.session_id,
            &init_pk,
            &sess.initiator_nonce,
            &resp_pk,
            &resp_nonce,
        );
        verify_ed25519_signature(&resp_pk, &transcript, &resp.transcript_signature)?;

        let mut granted = Vec::new();
        for c in &resp.granted_capabilities {
            if let Ok(cap) = Capability::from_str(c) {
                granted.push(cap);
            }
        }
        if granted.is_empty() {
            granted = Capability::default_pairing_set();
        }

        self.security.storage().save_trusted_device(
            &resp_id,
            sess.responder_display_name.as_deref().unwrap_or("Peer"),
            sess.responder_platform.unwrap_or(Platform::Unknown),
            &resp_pk,
            &granted,
        )?;

        Ok(resp_id)
    }

    pub fn list_pending_responder_sessions(&self) -> Result<Vec<PendingPairingView>> {
        let now_ms = now_unix_millis();
        let mut sessions = self
            .responder_sessions
            .lock()
            .map_err(|_| SynkroError::Pairing("lock poisoned".into()))?;
        sessions.retain(|_, s| s.expires_at_ms >= now_ms);
        Ok(sessions
            .values()
            .map(|s| PendingPairingView {
                session_id: s.session_id.clone(),
                peer_device_id: s.initiator_device_id.clone(),
                peer_display_name: s.initiator_display_name.clone(),
                peer_platform: s.initiator_platform,
                short_code: s.short_code.clone(),
                expires_at_ms: s.expires_at_ms,
                verified_by_peer: s.peer_verified,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_node(
        name: &str,
    ) -> (
        Arc<DeviceIdentity>,
        Arc<Storage>,
        Arc<SecurityManager>,
        PairingManager,
    ) {
        let id = Arc::new(DeviceIdentity::generate());
        let db = Arc::new(Storage::open_in_memory().unwrap());
        let sec = Arc::new(SecurityManager::new(id.clone(), db.clone()));
        let pair = PairingManager::new(name, Platform::Linux, sec.clone());
        (id, db, sec, pair)
    }

    #[test]
    fn full_pairing_and_capability_and_revocation_flow() {
        let (id_a, _db_a, _sec_a, pair_a) = make_node("Node-A");
        let (id_b, _db_b, sec_b, pair_b) = make_node("Node-B");
        let now = now_unix_millis();

        // Unpaired peer must be rejected.
        assert!(!sec_b
            .check_peer_trust(id_a.device_id(), &id_a.public_key_bytes())
            .unwrap());
        assert!(sec_b
            .authorize(id_a.device_id(), Capability::DeviceRead)
            .is_err());

        // Pairing flow
        let req = pair_a
            .start_pairing(vec![Capability::DeviceRead, Capability::FilesSend], now)
            .unwrap();
        let (challenge, code_b) = pair_b.handle_pair_request(&req, now).unwrap();
        let (verify, code_a) = pair_a.handle_pair_challenge(&challenge, now).unwrap();
        assert_eq!(code_a, code_b);

        let view = pair_b.handle_pair_verify(&verify, now).unwrap();
        assert!(view.verified_by_peer);

        // Wrong code must fail
        assert!(pair_b
            .approve_pairing(&req.session_id, "000000", None, now)
            .is_err());

        // Correct code succeeds
        let resp = pair_b
            .approve_pairing(
                &req.session_id,
                &code_b,
                Some(vec![Capability::DeviceRead]),
                now,
            )
            .unwrap();
        let paired_b = pair_a.handle_pair_response(&resp, now).unwrap();
        assert_eq!(&paired_b, id_b.device_id());

        // Trust & capability enforcement
        assert!(sec_b
            .check_peer_trust(id_a.device_id(), &id_a.public_key_bytes())
            .unwrap());
        assert!(sec_b
            .authorize(id_a.device_id(), Capability::DeviceRead)
            .is_ok());
        // FilesSend was NOT granted by Node-B
        assert!(sec_b
            .authorize(id_a.device_id(), Capability::FilesSend)
            .is_err());

        // Public key mismatch rejected
        let mut fake_pk = id_a.public_key_bytes();
        fake_pk[0] ^= 0xff;
        assert!(sec_b.check_peer_trust(id_a.device_id(), &fake_pk).is_err());

        // Revocation blocks everything
        assert!(sec_b
            .revoke_device(id_a.device_id(), "lost device")
            .unwrap());
        assert!(matches!(
            sec_b.check_peer_trust(id_a.device_id(), &id_a.public_key_bytes()),
            Err(SynkroError::Revoked(_))
        ));
        assert!(matches!(
            sec_b.authorize(id_a.device_id(), Capability::DeviceRead),
            Err(SynkroError::Revoked(_))
        ));
    }

    #[test]
    fn expired_pairing_and_replay_rejected() {
        let (_id_a, _db_a, sec_a, pair_a) = make_node("Node-A");
        let (_id_b, _db_b, _sec_b, pair_b) = make_node("Node-B");
        let now = now_unix_millis();

        let req = pair_a
            .start_pairing(vec![Capability::DeviceRead], now)
            .unwrap();
        let future = req.expires_at_ms + 1000;
        assert!(pair_b.handle_pair_request(&req, future).is_err());

        // Replay guard
        let env = synkro_protocol::build_envelope(
            sec_a.identity().device_id(),
            None,
            None,
            v1::envelope::Payload::Ping(v1::Ping {
                sequence: 1,
                sent_at_ms: now,
            }),
        );
        sec_a
            .validate_incoming_envelope(&env, now)
            .expect("first ok");
        assert!(sec_a.validate_incoming_envelope(&env, now).is_err());
    }
}
