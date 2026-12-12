# Security Policy

Security is a foundational requirement of SYNKRO.

## Security Model Summary

- **Device Identity**: Each node generates a unique Ed25519 keypair. `DeviceId` is derived deterministically from the SHA-256 digest of the Ed25519 public key.
- **Transport Security**: All peer-to-peer connections use QUIC with mutual TLS 1.3 (`rustls`). Self-signed Ed25519 X.509 certificates are verified by pinning the peer's `DeviceId` and Ed25519 public key in a custom `rustls` verifier.
- **Explicit Pairing**: LAN discovery via mDNS never implies trust. Pairing requires explicit user approval and out-of-band short-code / QR verification, with cryptographic signatures over the pairing transcript.
- **Revocation**: Revoking a device immediately terminates active sessions and blocks future mTLS handshakes and protocol operations.
- **Replay Protection**: Protocol envelopes carry unique message IDs, nonces, and expiration timestamps. Replayed nonces and expired messages are rejected.
- **Capability-Based Authorization**: Pairing does not grant all permissions. Every operation is checked against the peer's granted capabilities on the target node.
- **No Arbitrary Shell Execution**: Excluded by design.

## Reporting a Vulnerability

Please do not open public issues for security vulnerabilities. Report security issues privately to the maintainers with reproduction steps and impact assessment.
