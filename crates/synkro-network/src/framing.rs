use synkro_core::{Result, SynkroError};
use synkro_protocol::{decode_envelope, encode_frame, v1, MAX_FRAME_SIZE};

/// Sends a length-prefixed SKP `Envelope` over a QUIC send stream.
pub async fn send_envelope(send: &mut quinn::SendStream, env: &v1::Envelope) -> Result<()> {
    let frame = encode_frame(env)?;
    send.write_all(&frame)
        .await
        .map_err(|e| SynkroError::Network(format!("stream write failed: {e}")))?;
    Ok(())
}

/// Receives a length-prefixed SKP `Envelope` from a QUIC receive stream.
pub async fn recv_envelope(recv: &mut quinn::RecvStream) -> Result<v1::Envelope> {
    let mut len_buf = [0u8; 4];
    recv.read_exact(&mut len_buf)
        .await
        .map_err(|e| SynkroError::Network(format!("stream read length failed: {e}")))?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > MAX_FRAME_SIZE {
        return Err(SynkroError::Protocol(format!(
            "invalid incoming frame length: {len} (max {MAX_FRAME_SIZE})"
        )));
    }

    let mut body = vec![0u8; len];
    recv.read_exact(&mut body)
        .await
        .map_err(|e| SynkroError::Network(format!("stream read body failed: {e}")))?;
    decode_envelope(&body)
}
