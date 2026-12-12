# ADR-0001: Rust Workspace & SQLite Persistence with `rusqlite`

- **Status:** Accepted
- **Date:** 2026-12-11

## Context

SYNKRO requires a shared, cross-platform core engine with local per-node persistence for device identity metadata, trusted peers, capabilities, connection state, and audit logs.

## Options Considered

1. `rusqlite` (with `bundled` feature) and explicit SQL migrations.
2. `sqlx` with compile-time query checking.

## Decision

Standardize on `rusqlite` with the `bundled` feature and explicit versioned SQL migrations tracked in `schema_migrations`.

## Consequences

- Deterministic, zero-external-C-dependency SQLite builds across Linux, Windows, and Android.
- Simple synchronous/blocking DB access wrapped cleanly in `synkro-storage` without async pool complexity for local-only single-node SQLite files.
