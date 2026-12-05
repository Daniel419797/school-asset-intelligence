# Rust workspace

The initial workspace contains only:

- `sai-contracts`: small shared types for module manifests, capabilities, and event envelopes.
- `sai-kernel`: a minimal registry that validates module identity, core API compatibility, dependencies, and dependency cycles.

This is an M1 scaffold, not a complete runtime. It does not yet implement authentication, event persistence/dispatch, HTTP routes, database access, dynamic extensions, or production health reporting.

Run checks from this directory:

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
