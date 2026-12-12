# ADR-0003: QUIC + mTLS 1.3 with Ed25519 X.509 Pinning

- **Status:** Accepted
- **Date:** 2026-12-11

## Context

SYNKRO nodes are peers without a central CA. Connections must be encrypted, mutually authenticated, and resistant to impersonation and revoked-device reconnection.

## Options Considered

1. mTLS 1.3 over QUIC (`quinn` + `rustls` + `rcgen`) with self-signed Ed25519 X.509 certificates and custom `rustls` certificate verifiers pinning `DeviceId` / Ed25519 public keys.
2. Custom noise/application-layer handshake inside unauthenticated TLS.

## Decision

Use mTLS 1.3 over QUIC with `quinn` and `rustls`, generating self-signed Ed25519 X.509 certificates via `rcgen` and enforcing peer public-key / `DeviceId` pinning and revocation checks in custom `ClientCertVerifier` and `ServerCertVerifier` implementations.

## Consequences

- Standard TLS 1.3 mutual authentication at the transport layer.
- Revoked devices are rejected during the TLS handshake before any application data is processed.
- Pairing mode is explicitly scoped so untrusted peers can only execute the pairing flow.
