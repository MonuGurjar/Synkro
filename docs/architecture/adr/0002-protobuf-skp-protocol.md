# ADR-0002: Synkro Protocol (SKP) via Protocol Buffers (`prost`)

- **Status:** Accepted
- **Date:** 2026-12-11

## Context

SYNKRO needs a versioned, cross-language application protocol (`skp.v1`) for handshake, pairing, presence, and future sync/workflow messages.

## Options Considered

1. `prost` + `prost-build` compiling `.proto` files in `protocol/protobuf/`.
2. JSON or CBOR schemas.

## Decision

Use `prost` + `prost-build` in `synkro-protocol/build.rs` to compile `protocol/protobuf/skp/v1/*.proto` into strongly typed Rust structs.

## Consequences

- Strict, versioned binary message contracts with compact wire encoding and easy future bindings for Kotlin/C#/C++.
- Requires `protoc` to be available in the build environment.
