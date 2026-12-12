# SYNKRO Architecture Overview

## Layered Crate Dependency Graph

```
apps/synkro-node
  ├── synkro-network
  │     ├── synkro-protocol
  │     ├── synkro-identity
  │     ├── synkro-security
  │     ├── synkro-events
  │     └── synkro-core
  ├── synkro-discovery
  │     ├── synkro-events
  │     └── synkro-core
  ├── synkro-security
  │     ├── synkro-storage
  │     ├── synkro-identity
  │     ├── synkro-protocol
  │     └── synkro-core
  ├── synkro-storage
  │     └── synkro-core
  └── synkro-core
```

## Security & Trust Boundaries

1. **Discovery (`synkro-discovery`)**: Advertises `_synkro._udp.local.` via mDNS. Discovery is untrusted; it only provides candidate socket addresses and minimal public metadata.
2. **Identity (`synkro-identity`)**: Generates Ed25519 keypairs, derives `DeviceId = hex(SHA-256(pk)[..16])` (or full 32-byte hex), and generates self-signed Ed25519 X.509 certificates for mTLS.
3. **Transport (`synkro-network`)**: QUIC + mTLS 1.3 (`quinn` + `rustls`). Custom `rustls` certificate verifiers extract the peer's Ed25519 public key, derive `DeviceId`, reject revoked devices unconditionally, and enforce pairing-mode scoping for unknown peers.
4. **Authorization (`synkro-security`)**: Enforces explicit pairing, replay/nonce checks, expiration, and per-device capability checks on the target node.
5. **Persistence (`synkro-storage`)**: SQLite (`rusqlite` bundled) with versioned SQL migrations.
