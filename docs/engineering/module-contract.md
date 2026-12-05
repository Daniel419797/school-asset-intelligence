# Module contract

**Status:** Proposed M0 contract. Concrete Rust types will be implemented and tested in M1.

## 1. Module manifest

Each built-in module must declare:

- Stable module identifier.
- Human-readable name and purpose.
- Module version.
- Supported core contract/API version range.
- Required capabilities and permissions.
- Owned database schemas/tables.
- Published event types and versions.
- Consumed event types and versions.
- Required module dependencies.
- Configuration schema.
- Health/readiness behaviour.
- Migration responsibility.

A module must fail registration clearly when its manifest is invalid or a required dependency is unavailable.

## 2. Lifecycle

The initial lifecycle is:

1. Discover built-in module.
2. Parse and validate manifest.
3. Validate contract compatibility.
4. Resolve declared dependencies.
5. Initialize configuration and resources.
6. Run module migrations through the migration coordinator.
7. Register routes, handlers, and health checks.
8. Mark ready.
9. On shutdown, stop accepting new work, drain bounded in-flight work, and release resources.

The first release uses built-in modules compiled into the service. Dynamic third-party loading is not required.

## 3. Dependency rules

- Modules depend on stable interfaces, not another module's internal implementation.
- Modules do not directly query or mutate another module's tables.
- Shared identifiers and event contracts live in a small contracts crate.
- Avoid cyclic dependencies.
- Core mechanisms must not contain domain-specific inventory or audit policy.
- A module must declare the permissions required for each privileged operation.

## 4. Event envelope

The initial event envelope should carry:

| Field | Purpose |
|---|---|
| event_id | Globally unique event identifier |
| event_type | Stable namespaced event name |
| schema_version | Version of the event payload |
| occurred_at | Time the domain fact occurred |
| recorded_at | Time the platform persisted it |
| producer_module | Module that emitted the event |
| correlation_id | Groups related operations |
| causation_id | Identifies the command/event that caused this event |
| tenant_or_site_id | Site boundary, when multi-site support is enabled |
| payload | Typed, versioned event data |

Events must avoid unnecessary personal or sensitive data.

## 5. Delivery semantics

The system should assume event delivery can be repeated.

- Important state changes and outbox rows are committed in one database transaction.
- Dispatchers retry transient failures with bounded exponential backoff and jitter.
- Consumers record processed event IDs or use equivalent idempotency controls.
- Poison events are quarantined with diagnostics and an operator-visible state.
- Ordering guarantees are explicit per aggregate where required; global ordering is not assumed.
- Event schema changes must be backward-compatible or accompanied by an explicit version migration strategy.

## 6. Commands and queries

Commands request a state change and must be authorized and validated. Queries return data without mutating domain state.

Each command should have:
- A stable command name/version.
- Authenticated actor or agent identity.
- Authorization check.
- Input validation.
- Idempotency behaviour where retries are possible.
- Correlation identifier.
- Structured outcome and audit behaviour.

## 7. Data ownership

A module owns its schema and migration files. Cross-module reads use application-level query interfaces or maintained read projections. Cross-module writes use commands or events.

No module may depend on another module's private SQL model.

## 8. Failure and health

Modules expose readiness and health separately. A non-critical module failure should not prevent unrelated core functions from starting unless it is a declared hard dependency.

Health endpoints must not disclose secrets, internal credentials, or sensitive asset information.

## 9. Testing requirements

- Manifest validation tests.
- Contract compatibility tests.
- Dependency graph and cycle tests.
- Event serialization/version tests.
- Duplicate-delivery/idempotency tests.
- Outbox retry and poison-event tests.
- Authorization tests for privileged commands.
- Migration tests against a clean database and a prior supported schema.
