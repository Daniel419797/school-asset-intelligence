# Rust workspace

The initial workspace contains:

- **sai-contracts** — small shared types for module manifests, capabilities, and event envelopes.
- **sai-kernel** — module manifest registry, deterministic dependency-first startup ordering, capability-policy validation, a bounded in-process event bus, and the built-in module lifecycle contract.

## Kernel boundaries

Modules are compiled into the application for the first release. The registry validates module identity, API compatibility, dependencies, and dependency cycles before accepting a batch. Registration is atomic: a rejected batch does not partially modify the registry.

The host can enforce an explicit capability allowlist with `ModuleRegistry::register_all_with_policy`. The structural-only `register_all` method is useful for tests and trusted bootstrap code; production composition should use the policy-enforcing method.

The event bus is intentionally ephemeral. It does not guarantee replay or delivery across restarts. Durable delivery will be implemented with a database-backed outbox/inbox in a later milestone.

The lifecycle trait defines the contract but the orchestrator that invokes initialization, startup, health checks, and shutdown is not yet implemented.

## Checks

Run from this directory:

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
