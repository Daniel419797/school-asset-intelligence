# Rust workspace

The initial workspace contains:

- sai-contracts: small shared types for module manifests, capabilities, and event envelopes.
- sai-kernel: manifest validation, a bounded in-process event bus, and the built-in module lifecycle contract.

The in-process event bus is intentionally ephemeral. It does not guarantee replay or delivery across restarts. Durable delivery will be implemented with a database-backed outbox/inbox in a later milestone.

The lifecycle trait defines the contract but the orchestrator that invokes lifecycle transitions is not yet implemented.

Run checks from this directory:

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
