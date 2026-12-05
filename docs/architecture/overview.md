# Architecture overview

**Status:** Current architecture with future remote-replication boundary  
**Scope:** Initial school deployment, designed for later multi-site growth.

## 1. System goals

The system must maintain a trustworthy view of institutional assets while supporting both scheduled audits and opportunistic device discovery.

Primary goals:

- Discover approved hardware facts from Windows devices on the school network.
- Associate observations with durable asset records.
- Support manual registration and QR-based physical workflows.
- Preserve a history of assignment, location, condition, and maintenance changes.
- Compare audit observations with expected inventory and surface actionable exceptions.
- Operate on the school LAN without requiring internet connectivity for core workflows.
- Synchronize safely when remote connectivity is available.
- Provide role-appropriate access to staff and useful reports to management.

Non-goals for the first release:

- Remote control of school computers.
- Employee surveillance, keystroke collection, screen capture, or user activity monitoring.
- Automatic destructive remediation of devices.
- A distributed microservices deployment.
- An unrestricted plugin marketplace.

## 2. High-level topology

```mermaid
flowchart TB
    subgraph LAN["School Wi-Fi / LAN"]
        AG["Rust Windows Scanner"]
        WEB["Staff Dashboard / PWA"]
        API["Rust Core Service"]
        DB[("Local PostgreSQL")]
        QUEUE[("SQLite Agent Queue")]
        AG -->|"LAN HTTPS"| API
        AG --> QUEUE
        WEB -->|"LAN HTTPS"| API
        API --> DB
    end

    subgraph REMOTE["Optional Remote Environment"]
        CLOUD["Remote Access / Sync Endpoint"]
        RDB[("Remote PostgreSQL or Backup")]
    end

    API -.->|"Future authenticated sync (not enabled)"| CLOUD
    CLOUD --> RDB
```

The diagram is conceptual. The first deployment may use a single school-hosted service and database. A remote endpoint is optional and must not become a runtime dependency for LAN workflows.

### Operating modes

**LAN mode:** Staff dashboard, scanner submissions, QR lookups, audit review, and local reports work through the school network.

**Offline-from-internet mode:** If the internet fails but the school router and LAN remain operational, LAN workflows continue. No cloud dependency is required for local inventory, scanning, QR, audit, or reporting workflows.

**Client disconnected mode:** A scanner that cannot reach the authoritative server retains a bounded, durable SQLite queue; the staff PWA retains edits in IndexedDB. Both retry when the server becomes reachable, and neither claims a change was centrally committed before acknowledgement.

**Remote mode (future):** Not enabled. A secured gateway or remote replica requires an explicit school network, identity, TLS, data-residency, and operational approval. The current event outbox/inbox is local infrastructure, not a remote transport.

## 3. Microkernel-inspired modular monolith

The core is deliberately small. It provides shared mechanisms; it should not absorb every business rule.

### Core responsibilities

- Authentication and authorization enforcement.
- Module manifest validation and registration.
- Module lifecycle and health reporting.
- Versioned API routing.
- Event envelope validation and dispatch.
- Configuration and secret access boundaries.
- Database transaction boundaries and migration coordination.
- Observability: structured logs, metrics, traces, and health checks.

### Domain module responsibilities

Each module owns its domain rules, application services, persistence model, and tests. Modules must not write directly to another module's tables.

| Module | Responsibility | Initial priority |
|---|---|---|
| Inventory | Asset records, identifiers, lifecycle, status | Core |
| Discovery | Windows agent registration and hardware observations | Core |
| Audit Intelligence | Compare expected assets with audit evidence | Core |
| QR Identity | QR issuance, resolution, and physical identity workflow | Core |
| Access Control | Roles, permissions, and staff access policies | Core capability; shared enforcement |
| Maintenance | Faults, repairs, service history | Next |
| Reporting | PDF and CSV management reports | Next |
| Synchronization | Local durable queues, transactional domain-event outbox/inbox, checkpoints, and conflict handling | Core capability |
| Notifications | Actionable alerts and reminders | Later |
| Analytics | Trends, asset utilization, lifecycle insights | Later |

The module list is a planning boundary, not a requirement to create a separate crate for every row on day one. Closely related modules may initially share a crate while retaining explicit internal interfaces.

## 4. Data ownership and communication

- Inventory owns canonical asset records and asset lifecycle transitions.
- Discovery owns scanner enrollment, scan sessions, and raw hardware observations.
- Audit Intelligence consumes inventory snapshots and discovery observations; it produces findings and review tasks.
- QR Identity owns QR token issuance and resolution metadata. The QR code should contain an opaque identifier or URL, not sensitive asset data.
- Maintenance owns service cases and repair events, linked to an asset through a public domain identifier.
- Reporting reads through documented query interfaces or projections; it does not become a second source of truth.
- Synchronization owns delivery state, idempotency records, checkpoints, and conflict workflows.

### Communication rules

1. Direct calls are permitted for synchronous queries or commands through an explicit module interface.
2. Events communicate completed domain facts and asynchronous work.
3. A module may not import another module's persistence implementation.
4. Cross-module changes must use a documented application interface or event.
5. Events are versioned and carry stable identifiers.
6. Event handlers must be idempotent.
7. Delivery is at-least-once where retries are required; consumers must tolerate duplicates.
8. Important state changes and their outbox events must be committed atomically.

## 5. Asset identity and device observations

A hostname is not a durable asset identity. A computer may be renamed, reimaged, repaired, or have components replaced.

The design distinguishes:

- **Asset ID:** A server-generated immutable identifier for the institution's inventory record.
- **Physical tag ID:** A random, opaque identifier represented by a QR label.
- **Device observations:** Hardware attributes collected at a point in time.
- **Candidate device fingerprint:** A carefully weighted combination of approved attributes used to suggest whether an observation matches an existing asset.

A fingerprint is evidence, not an infallible identity. Matching must account for missing fields, hardware replacement, virtual machines, cloned images, and duplicate or spoofed attributes. Low-confidence matches must be sent for human review.

Collect only the hardware facts needed for inventory and support. The exact allowlist will be specified before the scanner is implemented.

## 6. Audit intelligence

An audit is a time-bounded set of observations, not simply a list of computers that responded.

The comparison engine should produce explainable findings:

- Newly observed: an observation has no confident match to an expected asset.
- Not observed: an expected asset was not seen in the audit scope.
- Possible duplicate: multiple records or observations may represent the same physical device.
- Changed: selected hardware or identity attributes differ from prior observations.
- Damaged: a condition report was entered by an authorized person; hardware telemetry alone must not infer physical damage.
- Location or assignment discrepancy: the observed or reported context differs from the expected record.

Each finding should include evidence, confidence, rule/version, audit scope, timestamp, and review status. "Not observed" must never be presented as proof that an asset is stolen or permanently missing.

## 7. Storage strategy

- PostgreSQL is the authoritative database for the central service.
- SQLite is appropriate for durable local queues and agent state.
- Database migrations are versioned and tested.
- Each module owns its schema or clearly namespaced tables.
- Cross-module reporting uses stable read interfaces or maintained projections.
- Backups and restore procedures are part of deployment readiness.

The initial school deployment may run the API and PostgreSQL on one dedicated host. The developer laptop is a development host only, not a permanent production dependency.

## 8. Security boundaries

- TLS for traffic that leaves a trusted local process boundary; authenticated transport on the LAN.
- Per-agent enrollment credentials with rotation and revocation.
- Staff authentication and role-based authorization.
- Least privilege for scanner collection and module capabilities.
- Input validation and payload size limits.
- Rate limiting for enrollment, QR resolution, and authentication endpoints.
- Audit logs for administrative and asset-changing actions.
- Secrets excluded from source control and logs.
- Signed or otherwise authenticated update distribution for scanner binaries.
- Remote access through a secured gateway or VPN; never expose a raw database port publicly.

See [Threat model](../security/threat-model.md).

## 9. Observability and reliability

The system must expose:

- Service and module health.
- Scanner last-seen time and version.
- Pending, acknowledged, retried, and failed submissions.
- Audit run status and scope.
- Sync lag and unresolved conflicts.
- Database backup status.
- Structured, privacy-conscious logs.

A successful HTTP response is not enough to prove an entire audit has completed. The system must distinguish received, validated, processed, and reviewed states.

## 10. Deployment portability

Configuration must be externalized. The application must not depend on a developer's home directory, personal laptop, or fixed IP address.

A deployment should be reproducible from documented steps and should support:

- A school-hosted Linux or Windows-compatible service host (host OS decision remains open).
- A stable LAN hostname or reserved DHCP address.
- Database backup and restore.
- Scanner enrollment and revocation.
- Versioned upgrades and rollback guidance.
- Optional remote synchronization without changing the domain model.
