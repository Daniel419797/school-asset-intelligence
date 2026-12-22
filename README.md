# School Asset Intelligence

A local-first asset inventory and audit platform for schools and other multi-device environments.

School Asset Intelligence is being designed to make it possible to discover, identify, track, audit, and report on school-owned devices across a local network. Its first deployment target is a school environment with 100+ Windows laptops, shared staff access, and intermittent access to the person responsible for operating the system.

> **Project status:** Active implementation; not production-ready. The Rust workspace includes the microkernel-inspired module host, inventory, identity, discovery, and audit domains; authenticated Axum APIs; transactional asset history; agent-to-asset reconciliation; opaque revocable QR credentials; immutable audit snapshots and review workflows; duplicate investigations; time-bounded exceptions; and hardware-profile change detection. The Next.js staff dashboard includes the interactive Device Constellation, asset history and editing, PWA shell, printable QR labels, phone-camera QR resolution, audit review, scanner history, coordinated multi-agent batches, and print-ready PDF / CSV reports. The Rust Windows scanner uses a durable SQLite outbox, idempotent submission, machine-scoped DPAPI credentials, scheduled scans, and pull-based batch jobs. The server now publishes versioned asset, maintenance, QR-credential metadata, scanner-registry/link, scan-lifecycle, observation, coordinated scan-batch/job, staff-identity, audit-review, notification-read, scheduled-report, report-export, and archive-access events transactionally, with a durable consumer inbox, per-aggregate checkpoints, and a multi-instance-safe local archive worker. Inventory managers can inspect synchronization backlog, oldest-event age, stalled-consumer warnings, and broken event-stream integrity warnings in the reporting dashboard, including affected aggregate IDs and observed version ranges. Managers can repair stream metadata only when the immutable event sequence is complete, with a required reason and an actor-attributed recovery event; event records are never rewritten. The scanner now has bounded durable retry/backoff and local rejection inspection. Reporting includes audited CSV/PDF exports and scanner/lifecycle summaries; actionable high/medium audit findings enter a persistent staff inbox with per-user read receipts and reason-bearing review history. The management report now includes daily lifecycle-transition and latest-per-day audit trends. Scheduled reporting now supports persistent interval schedules, automatic execution, immutable JSON archives containing inventory totals and audit evidence, per-retrieval access history, and audited archive downloads. Remaining work includes remote transport only after an approved deployment decision, broader synchronization outage/reconnect and duplicate-delivery integration scenarios, signed binaries and managed upgrades, a tested off-host backup/restore rehearsal, security review, and a controlled school pilot. PostgreSQL synchronization tests now cover transactional rollback, concurrent writers and consumers, durable checkpoint restart, invalid event-envelope references, and rollback plus retry after an injected checkpoint failure, detection beyond the 20-stream diagnostic sample, safe metadata recovery, rejection of version gaps and stale versions, and rollback when recovery audit-event insertion fails; these tests are wired into CircleCI but have not yet been executed. CircleCI validation is an active acceptance gate for the current implementation. A complete green run on the current `main` head is still required; a historical green run does not satisfy that gate.

## Why this project exists

Manual asset registers become unreliable when devices move, are repaired, renamed, replaced, or disappear from a routine inspection. This project aims to provide a repeatable evidence trail for the state of an institution's assets.

The initial scope includes:

- A central inventory service and staff dashboard.
- A lightweight Windows scanner that discovers approved device information and submits it over the school Wi-Fi/LAN.
- Batch collection for auditing multiple devices.
- QR-based physical identification, with phone-based scanning and controlled editing.
- Audit comparisons that flag newly observed, missing, duplicated, changed, and damaged assets for human review.
- Asset history, assignments, maintenance records, and accountability.
- PDF reports and shared staff access.
- Local operation when internet access is unavailable, with safe synchronization when connectivity returns.

## Architectural direction

The backend will be Rust-first and use a **microkernel-inspired modular monolith**:

- A small core owns identity, authorization, module registration, configuration, API boundaries, and reliable event dispatch.
- Domain modules own their behaviour and data boundaries.
- Modules communicate through versioned contracts and events rather than reaching into one another's tables.
- The first deployment is a single service for operational simplicity. Modules are not separate microservices.
- Future third-party or independently developed extensions may be isolated with WebAssembly/WASI after the core is stable.

This is an application architecture inspired by microkernel principles. It is not an operating-system microkernel.

## Planned technology baseline

| Area | Direction |
|---|---|
| Core/backend | Rust |
| HTTP API | Axum |
| Async runtime | Tokio |
| Database access | SQLx |
| Central database | PostgreSQL |
| Local persistence and queued work | SQLite |
| Windows discovery agent | Rust |
| Web dashboard | Next.js + TypeScript |
| Mobile field interface | Progressive Web App |
| API contract | Versioned HTTP API and OpenAPI |
| Extension isolation (future) | WebAssembly/WASI |

These are initial choices, subject to validation with working prototypes and deployment tests.

## Repository map

- `docs/architecture/` — system structure and architecture decisions.
- `docs/api/openapi.yaml` — current versioned HTTP API contract.
- `docs/engineering/` — module contracts and engineering rules.
- `docs/security/` — threat model and security requirements.
- `apps/web/` — Next.js staff dashboard with authenticated Device Constellation and inventory workflows.
- `crates/` — Rust workspace, shared contracts, kernel, inventory, identity, discovery, audit, transactional synchronization outbox/inbox, and executable server host.
- `agents/windows-scanner/` — canonical Rust Windows scanner, durable SQLite outbox, DPAPI-backed credentials, and managed installation/update scripts.
- `deploy/windows/` — legacy deployment path retained for migration reference; do not use for new installations or upgrades.
- `deploy/` — planned deployment and operations assets.

Some planned directories and modules remain intentionally absent until their first working components are ready.

## Continuous integration

CircleCI is the project's CI provider. The pipeline is defined in `.circleci/config.yml` and validates the Rust server workspace, Windows scanner workspace, Windows GNU cross-compilation of the DPAPI implementation, and Next.js type-check/build. Rust formatting and Clippy warnings are treated as failures.

To activate CI, connect this GitHub repository to CircleCI and enable the project. GitHub Actions is not used by this repository.

## Development principles

1. Local network operations must not depend on a cloud round trip.
2. A loss of internet must not silently lose collected inventory evidence.
3. Duplicate submissions and retries must be safe.
4. Asset identity must not depend only on a computer's hostname.
5. Audit findings are evidence for review, not automatic declarations of loss or damage.
6. Every important change must have an attributable audit record.
7. Modules must have explicit contracts, permissions, ownership, and tests.
8. Security and privacy must be designed before collecting device data.
9. Deployment must be portable from a developer machine to a permanent school host.
10. Features are complete only when tested against realistic LAN and failure scenarios.

## Current implementation focus

The core inventory, scanner, QR, audit-review, and coordinated batch workflows are implemented in code, but the roadmap exit gates remain open until they are exercised with realistic integration and operational evidence. Current build priorities are signed agent distribution and managed upgrades, off-host backup replication and restore rehearsal, and deployment/recovery hardening. The repository's authoritative task-level status is [the implementation roadmap](docs/architecture/roadmap.md). CircleCI is configured as the required validation provider; a successful run on the current `main` head is still an open acceptance gate. On checkpoint `f50b4b3` (17 December 2026), GitHub reported Socket Security success and Vercel pending; the later `4316dc9` roadmap commit had no reported check runs or combined statuses. No CircleCI status is reported on either checkpoint. The last recorded SonarCloud quality-gate failure is from `319e064` (3.5% new-code duplication); no passing SonarCloud result on a later head is established. The latest backup/restore regression additions are committed, but neither their shell syntax nor PostgreSQL execution has been verified in this environment. Neither Vercel nor SonarCloud status substitutes for CircleCI. Do not describe the system as production-ready until the current-head CI, security, recovery, Windows, LAN, and school-pilot gates have evidence. See also the [architecture overview](docs/architecture/overview.md), [server instructions](crates/server/README.md), [actionable notifications](docs/actionable-notifications.md), and [operational trends](docs/operational-trends.md), and [scheduled reporting](docs/scheduled-reporting.md), and [database backup and recovery](docs/database-backup-recovery.md).

## Data and privacy

Do not commit real school records, student or staff personal data, device serial numbers, MAC addresses, credentials, tokens, private network details, database files, or production configuration. Use synthetic fixtures for examples and tests. Keep secrets in environment variables or a deployment secret store.

The repository is public for portfolio visibility. Public visibility does not grant an open-source license; no license has been selected yet.
