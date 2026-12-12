# ADR-0004: Pure-Rust mDNS/DNS-SD LAN Discovery

- **Status:** Accepted
- **Date:** 2026-12-11

## Context

Nodes must discover each other on a local area network without cloud services or heavy native daemon dependencies during early development.

## Options Considered

1. Pure-Rust `mdns-sd` crate (`_synkro._udp.local.`).
2. OS-specific Avahi/Bonjour C bindings.

## Decision

Use the pure-Rust `mdns-sd` crate for Stage 3 LAN discovery, advertising `_synkro._udp.local.` with minimized metadata.

## Consequences

- Cross-platform builds without Avahi/Bonjour C library dependencies.
- Discovery remains strictly untrusted; all trust decisions are deferred to `synkro-security`.
