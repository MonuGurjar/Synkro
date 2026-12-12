use prost::Message;
use rand::RngCore;
use synkro_core::{
    now_unix_millis, DeviceId, Result, SynkroError, SKP_MAX_VERSION, SKP_MIN_VERSION, SKP_VERSION_1,
};
use uuid::Uuid;

pub mod v1 {
    include!(concat!(env!("OUT_DIR"), "/skp.v1.rs"));
}

/// Maximum allowed framed SKP message size (1 MiB) to guard against resource exhaustion.
pub const MAX_FRAME_SIZE: usize = 1024 * 1024;

/// Default envelope TTL in milliseconds (30 seconds).
pub const DEFAULT_ENVELOPE_TTL_MS: u64 = 30_000;

/// Minimum nonce length in bytes.
pub const MIN_NONCE_LEN: usize = 16;

/// Negotiates a mutually supported SKP protocol version.
pub fn negotiate_version(peer_min: u32, peer_max: u32) -> Result<u32> {
    if peer_min == 0 || peer_max < peer_min {
        return Err(SynkroError::Protocol(format!(
            "invalid peer version range [{peer_min}, {peer_max}]"
        )));
    }
    let low = peer_min.max(SKP_MIN_VERSION);
    let high = peer_max.min(SKP_MAX_VERSION);
    if low <= high {
        Ok(high)
    } else {
        Err(SynkroError::Protocol(format!(
            "incompatible protocol versions: local [{SKP_MIN_VERSION}, {SKP_MAX_VERSION}], peer [{peer_min}, {peer_max}]"
        )))
    }
}

/// Builds a fresh `v1::Envelope` with a random UUID `message_id`, 16-byte nonce, and expiry.
pub fn build_envelope(
    source: &DeviceId,
    destination: Option<&DeviceId>,
    correlation_id: Option<String>,
    payload: v1::envelope::Payload,
) -> v1::Envelope {
    let mut nonce = vec![0u8; 16];
    rand::thread_rng().fill_bytes(&mut nonce);
    let now = now_unix_millis();

    v1::Envelope {
        protocol_version: SKP_VERSION_1,
        message_id: Uuid::new_v4().to_string(),
        correlation_id: correlation_id.unwrap_or_default(),
        source_device_id: source.as_str().to_string(),
        destination_device_id: destination
            .map(|d| d.as_str().to_string())
            .unwrap_or_default(),
        created_at_ms: now,
        expires_at_ms: now + DEFAULT_ENVELOPE_TTL_MS,
        nonce,
        payload: Some(payload),
    }
}

/// Validates structural invariants, protocol version, device IDs, nonce, and expiry of an incoming envelope.
pub fn validate_envelope(env: &v1::Envelope, now_ms: u64) -> Result<()> {
    if env.protocol_version < SKP_MIN_VERSION || env.protocol_version > SKP_MAX_VERSION {
        return Err(SynkroError::Protocol(format!(
            "unsupported protocol version: {}",
            env.protocol_version
        )));
    }
    if env.message_id.trim().is_empty() {
        return Err(SynkroError::Protocol("missing message_id".into()));
    }
    DeviceId::parse(&env.source_device_id)?;
    if !env.destination_device_id.is_empty() {
        DeviceId::parse(&env.destination_device_id)?;
    }
    if env.nonce.len() < MIN_NONCE_LEN {
        return Err(SynkroError::Protocol(format!(
            "nonce too short: {} bytes (minimum {MIN_NONCE_LEN})",
            env.nonce.len()
        )));
    }
    if env.expires_at_ms == 0 {
        return Err(SynkroError::Protocol("missing expires_at_ms".into()));
    }
    if now_ms > env.expires_at_ms {
        return Err(SynkroError::Protocol("envelope expired".into()));
    }
    if env.payload.is_none() {
        return Err(SynkroError::Protocol("empty envelope payload".into()));
    }
    Ok(())
}

/// Encodes an `Envelope` into a length-prefixed frame (`u32` big-endian length + protobuf bytes).
pub fn encode_frame(env: &v1::Envelope) -> Result<Vec<u8>> {
    let body_len = env.encoded_len();
    if body_len > MAX_FRAME_SIZE {
        return Err(SynkroError::Protocol(format!(
            "encoded envelope size {body_len} exceeds max frame size {MAX_FRAME_SIZE}"
        )));
    }
    let mut buf = Vec::with_capacity(4 + body_len);
    buf.extend_from_slice(&(body_len as u32).to_be_bytes());
    env.encode(&mut buf)
        .map_err(|e| SynkroError::Protocol(format!("protobuf encode error: {e}")))?;
    Ok(buf)
}

/// Decodes an `Envelope` from protobuf body bytes (after length prefix has been read and bounded).
pub fn decode_envelope(bytes: &[u8]) -> Result<v1::Envelope> {
    if bytes.len() > MAX_FRAME_SIZE {
        return Err(SynkroError::Protocol(format!(
            "frame size {} exceeds max {MAX_FRAME_SIZE}",
            bytes.len()
        )));
    }
    v1::Envelope::decode(bytes)
        .map_err(|e| SynkroError::Protocol(format!("protobuf decode error: {e}")))
}

/// Helper to construct an `ErrorResponse` payload.
pub fn error_payload(
    code: v1::ErrorCode,
    message: impl Into<String>,
    retryable: bool,
) -> v1::envelope::Payload {
    v1::envelope::Payload::ErrorResponse(v1::ErrorResponse {
        code: code as i32,
        message: message.into(),
        retryable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_device_id(ch: char) -> DeviceId {
        DeviceId::parse(ch.to_string().repeat(64)).unwrap()
    }

    #[test]
    fn envelope_round_trip_and_validation() {
        let src = test_device_id('a');
        let dst = test_device_id('b');
        let env = build_envelope(
            &src,
            Some(&dst),
            None,
            v1::envelope::Payload::Ping(v1::Ping {
                sequence: 42,
                sent_at_ms: 123456,
            }),
        );

        let frame = encode_frame(&env).expect("encode frame");
        let len = u32::from_be_bytes(frame[..4].try_into().unwrap()) as usize;
        assert_eq!(len, frame.len() - 4);

        let decoded = decode_envelope(&frame[4..]).expect("decode");
        validate_envelope(&decoded, env.created_at_ms).expect("valid");
        assert_eq!(decoded.source_device_id, src.as_str());
        assert_eq!(decoded.destination_device_id, dst.as_str());
        match decoded.payload.unwrap() {
            v1::envelope::Payload::Ping(p) => assert_eq!(p.sequence, 42),
            other => panic!("unexpected payload: {other:?}"),
        }
    }

    #[test]
    fn version_negotiation_cases() {
        assert_eq!(negotiate_version(1, 1).unwrap(), 1);
        assert_eq!(negotiate_version(1, 3).unwrap(), 1);
        assert!(negotiate_version(2, 3).is_err());
        assert!(negotiate_version(0, 1).is_err());
        assert!(negotiate_version(3, 1).is_err());
    }

    #[test]
    fn malformed_and_expired_envelopes_rejected() {
        assert!(decode_envelope(&[0xff, 0xff, 0xff, 0x01]).is_err());

        let src = test_device_id('a');
        let mut env = build_envelope(
            &src,
            None,
            None,
            v1::envelope::Payload::Ping(v1::Ping {
                sequence: 1,
                sent_at_ms: 1,
            }),
        );

        // Expired
        let expired_now = env.expires_at_ms + 1;
        assert!(validate_envelope(&env, expired_now).is_err());

        // Short nonce
        env.nonce = vec![1, 2, 3];
        assert!(validate_envelope(&env, env.created_at_ms).is_err());

        // Empty payload
        env.nonce = vec![0u8; 16];
        env.payload = None;
        assert!(validate_envelope(&env, env.created_at_ms).is_err());
    }
}
