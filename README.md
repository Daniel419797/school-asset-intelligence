# School Asset Intelligence

A local-first asset inventory and audit platform for schools and other multi-device environments.

School Asset Intelligence is being designed to make it possible to discover, identify, track, audit, and report on school-owned devices across a local network. Its first deployment target is a school environment with 100+ Windows laptops, shared staff access, and intermittent access to the person responsible for operating the system.

> **Project status:** Early implementation. The Rust contracts, kernel registry, lifecycle orchestrator, event bus, and initial HTTP host are under active development. The PostgreSQL inventory and staff identity foundations, authenticated inventory API, append-only audit history, and first Device Constellation projection are implemented. The initial Next.js staff dashboard now supports sign-in, asset registration, condition/lifecycle updates, search, grouped map/list views, administrator-only staff account management, and scanner-agent enrollment/revocation. The discovery API accepts idempotent observations and the Constellation displays unmatched devices by assigned department/location. The first Rust scanner binary now collects an allowlisted device snapshot, persists observations in a local SQLite queue, and submits them through the authenticated scan API. A Windows scheduled-task installer is included; scanner credentials are machine-protected with DPAPI and the token/outbox directory is restricted to SYSTEM and local Administrators. Windows-specific manufacturer/model enrichment, uninstall and managed upgrades, reconciliation, QR workflows, audit intelligence, and broad remote deployment remain in progress; this is not production-ready.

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
- `crates/` — Rust workspace, shared contracts, kernel, and executable server host.
- `agents/windows-scanner/` — Rust endpoint scanner, durable SQLite outbox, DPAPI token provisioning, and scheduled-task installer.
- `deploy/` — planned deployment and operations assets.

Some planned directories and modules remain intentionally absent until their first working components are ready.

## Continuous integration

CircleCI is the project's CI provider. The pipeline is defined in `.circleci/config.yml` and runs Rust formatting checks, the full workspace test suite, and Clippy with warnings treated as errors.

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

## Current milestone

**M2 — Identity, access, inventory, and Constellation foundation (in progress)**

The workspace now contains shared contracts, module registration and capability validation, lifecycle orchestration, an executable Axum host, PostgreSQL inventory persistence, staff identity with hashed bearer sessions, role-protected inventory endpoints, reason-bearing append-only audit history, and a grouped Constellation read model that includes latest scanner observations. Scanner enrollment, revocation, scan-run ingestion, and idempotent observation persistence are implemented. The Next.js dashboard uses an HttpOnly session cookie and a server-side API proxy. The server can optionally connect to PostgreSQL at startup and applies a shared ordered migration stream; it binds to loopback by default. See [Architecture overview](docs/architecture/overview.md), the [implementation roadmap](docs/architecture/roadmap.md), and [server instructions](crates/server/README.md).

## Data and privacy

Do not commit real school records, student or staff personal data, device serial numbers, MAC addresses, credentials, tokens, private network details, database files, or production configuration. Use synthetic fixtures for examples and tests. Keep secrets in environment variables or a deployment secret store.

The repository is public for portfolio visibility. Public visibility does not grant an open-source license; no license has been selected yet.
