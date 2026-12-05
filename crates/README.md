# Rust workspace

The initial workspace contains:

- **sai-contracts** — small shared types for module manifests, capabilities, and event envelopes.
- **sai-kernel** — module manifest registry, deterministic dependency-first startup ordering, capability-policy validation, a bounded in-process event bus, lifecycle contract, and sequential module orchestrator.
- **sai-server** — executable Axum host with validated configuration, structured tracing, liveness/readiness, and module-status endpoints.
- **sai-inventory** — PostgreSQL-backed asset records, lifecycle/condition types, validation, search, and transactionally recorded append-only history.
- **sai-identity** — local staff accounts, Argon2id password verification, revocable hashed sessions, failed-login lockouts, role policy, and immutable staff-administration events.
- **sai-discovery** — per-device scanner enrollment, revocation, idempotent scan runs, bounded observation batches, latest-observation projections, and reason-bearing asset reconciliation.
- **sai-audit** — live findings for unmatched devices, duplicate hostnames, never-observed/stale/missing linked devices, and staff-reported damaged assets; immutable audit snapshots, reason-bearing review workflows, and a persistent staff notification inbox.
- **migrations/** — one ordered PostgreSQL migration stream shared by domain repositories, avoiding independent migration histories on the same database.

## Kernel boundaries

Modules are compiled into the application for the first release. The registry validates module identity, API compatibility, dependencies, and dependency cycles before accepting a batch. Registration is atomic: a rejected batch does not partially modify the registry.

The host can enforce an explicit capability allowlist with `ModuleRegistry::register_all_with_policy`. The structural-only `register_all` method is useful for tests and trusted bootstrap code; production composition should use the policy-enforcing method.

The event bus is intentionally ephemeral. It does not guarantee replay or delivery across restarts. Durable delivery will be implemented with a database-backed outbox/inbox in a later milestone.

The orchestrator validates the complete module set before executing code, initializes and starts modules in dependency order, exposes runtime status and health messages, and shuts modules down in reverse order. Startup is sequential in this release. A failed startup triggers best-effort cleanup of modules that completed initialization or startup. An orchestrator instance accepts only one startup attempt; create a fresh instance for a deliberate process-level restart.

## Checks

Run from this directory:

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
