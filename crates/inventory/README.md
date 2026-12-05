# Inventory domain

This crate owns canonical institutional asset records and their change history.

## Initial data model

- Asset IDs are server-generated UUIDs and never depend on hostnames.
- Asset codes are institution-facing identifiers and are unique without regard to letter case.
- Physical QR identifiers are a separate concern and are not embedded in the asset code.
- Condition is an explicit staff-reported field; hardware telemetry never infers physical damage.
- Lifecycle is separate from condition. A damaged device can remain active or move into repair. Ordinary transitions are active → in repair/retired and in repair → active/retired; retired is terminal without a separate authorized reinstatement process.
- Every create, condition-change, and lifecycle-change operation writes an append-only history row in the same PostgreSQL transaction as the asset mutation. Every history entry records its actor, action, reason, before/after state, and timestamp.

The first schema intentionally excludes serial numbers, MAC addresses, hardware UUIDs, user accounts, and free-form notes. The scanner collection allowlist and retention policy must be approved before those fields are introduced.

## Persistence

The crate uses the ordered shared SQL migration stream under `crates/migrations/`. Connect with `PgInventoryRepository::connect`; this creates a bounded connection pool and applies pending migrations.

The repository supports asset creation, lookup, paginated search, condition changes, lifecycle transitions, history retrieval, and revocable opaque QR tokens. QR token hashes are stored server-side; raw tokens are returned once and are never included in access URLs. Issuance, replacement, and revocation write immutable reason-bearing events. Mutation commands require a non-empty reason so the audit timeline captures why a change was made. Lifecycle transitions are validated in the domain layer; a retired asset cannot be reactivated through the ordinary workflow. API authentication and actor attribution must be supplied by the server layer before staff-facing write endpoints are exposed.

## Current boundary

The repository is a persistence/domain component, not an HTTP API. It must not be imported by unrelated modules as a shortcut around inventory application interfaces.
