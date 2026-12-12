# Contributing to VOID / SYNKRO

Thank you for contributing to SYNKRO.

## Engineering Standards

1. **Crate Boundaries**: Respect dependency direction. `synkro-protocol` must not depend on UI or OS adapters. `synkro-security` owns authorization policy. Discovery never implies trust.
2. **No Custom Cryptography**: Use established primitives (`ed25519-dalek`, `rustls`, `sha2`, `hmac`, `rcgen`).
3. **Never Log Secrets**: Private keys, pairing secrets, clipboard contents, and file contents must never be logged.
4. **Tests Required**: Every change must include unit, integration, or security tests covering success, failure, and malformed input paths.
5. **Formatting & Linting**: All PRs must pass:
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
6. **ADRs**: Record major architectural decisions in `docs/architecture/adr/` using `0000-template.md`.
