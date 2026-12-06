# Implementation roadmap

**Status:** Active implementation. Milestones are sequential unless a dependency is explicitly satisfied.

## M0 — Architecture foundation

- [x] Confirm Rust-first, microkernel-inspired modular monolith direction.
- [x] Define local-first and offline behaviour.
- [x] Define initial module boundaries and data ownership.
- [x] Define security principles and threat areas.
- [x] Establish repository safety rules.
- [ ] Review and approve open architecture decisions.

**Exit gate:** Core design decisions are recorded, unresolved decisions are visible, and module contracts are stable enough to prototype.

## M1 — Core kernel and workspace

- [x] Establish the Rust workspace and shared contracts/kernel crate boundaries.
- [x] Implement environment-backed server configuration with validation and a loopback-only default.
- [x] Implement module manifests, capability-policy validation, dependency ordering, lifecycle, and health reporting.
- [x] Implement a versioned event envelope and bounded in-process event notification bus.
- [x] Add structured tracing, liveness/readiness endpoints, and module-status endpoint.
- [x] Establish CircleCI formatting, workspace test, and Clippy jobs.
- [x] Add basic Prometheus metrics for process uptime and module readiness.
- [ ] Verify the executable service and all workspace checks in CircleCI.

**Exit gate:** A minimal service starts reproducibly, registers built-in modules, exposes health, and passes automated tests. The exit gate remains open until CircleCI evidence is reviewed.

## M2 — Identity, access, and inventory

- [x] Implement local staff identities, Argon2id password hashing, first-admin bootstrap, 12-hour hashed bearer sessions, revocation, account deactivation, and per-account failed-login lockout.
- [x] Define administrator, inventory manager, technician, and viewer roles; enforce role checks on inventory API commands.
- [x] Add administrator-only staff list/create/role-change/deactivation/history endpoints with immutable reason-bearing audit events.
- [ ] Add password changes/recovery and account invitation/reset workflows.
- [x] Establish PostgreSQL asset records, unique institutional asset codes, condition/lifecycle types, validation, lookup, and paginated search.
- [x] Record asset creation, condition changes, and lifecycle changes in the same transaction as the asset mutation; history captures actor, reason, before/after state, and timestamp and is append-only at the database layer.
- [x] Implement explicit active/in-repair/retired lifecycle transitions, with retired assets terminal in the ordinary workflow.
- [x] Attribute asset API mutations to the authenticated staff identity; denied-action security event logging remains to be added.
- [x] Add an authenticated Constellation read-model endpoint grouping canonical assets and latest scanner candidates by department/location, with condition/lifecycle and freshness states.
- [x] Build the initial staff dashboard and interactive visual Constellation with searchable map/list views, asset detail/history, reason-bearing condition/lifecycle updates, unmatched discovery candidates, and linked-device freshness.

**Exit gate:** Authorized staff can create, update, search, and review assets; unauthorized actions are rejected and audited. The Constellation groups registered and discovered devices, distinguishes online/stale/missing states, and opens canonical asset details or candidate observation history.

## M3 — Windows discovery agent

- [x] Define an initial allowlist of collected hardware attributes (hostname, OS, CPU model, memory, and disk capacity).
- [x] Implement agent enrollment and revocation APIs with hashed per-agent credentials.
- [x] Implement authenticated scan-run creation, batch observation ingestion, idempotency, and completion APIs.
- [x] Add the first Rust scanner executable with a durable SQLite observation queue and LAN submission.
- [x] Add Windows-specific CIM/SMBIOS enrichment for manufacturer and device model, leaving unavailable or generic values unset.
- [x] Add a Windows scheduled-task installer with a SYSTEM task principal, machine-scoped DPAPI token protection, and restrictive configuration/queue ACLs.
- [x] Add an uninstall script that removes the scheduled task, executable, and local DPAPI credential; local outbox purge is explicit.
- [x] Add an administrator-initiated Windows updater that pins an independently configured Authenticode publisher thumbprint, rejects invalid signatures and non-forward versions, verifies the staged executable, and rolls back failed replacement.
- [ ] Establish the production code-signing certificate, signed release pipeline/manifest, and managed fleet rollout.
- [ ] Add Windows service installation and health-verified managed upgrades.
- [x] Add durable bounded exponential retry/backoff with jitter for queued observations, preserving retry timing across process restarts.
- [x] Retain rejected observations and expose local pending/rejected counts and rejection reasons through the scanner `--status` command.
- [x] Add scan-run history with live polling of running statuses and accepted/duplicate/rejected observation counts.
- [x] Add durable multi-agent scan batches with expected agent counts, expiring job leases, retry limits, partial-failure rollups, and agent-level job state.
- [x] Publish scan-batch creation, per-agent job lease, completion, and failure events in the same transactions as batch/job state changes.
- [x] Expose the latest persisted agent observations as provisional Device Constellation nodes.
- [x] Poll active scan-run state and accepted observation counts into a live Device Constellation banner.
- [x] Refresh Constellation observations every five seconds during active scanner runs and once after the final run completes, without a full page reload.

**Exit gate:** A disconnected agent safely queues observations and submits them with exactly-once effect despite at-least-once delivery. A running batch scan visibly updates the Constellation and exposes partial failures.

## M4 — QR and mobile field operations

- [x] Generate 256-bit opaque QR tokens, store only token hashes, and support reason-bearing issue/reissue/revocation with immutable events.
- [x] Render printable physical asset labels in the staff dashboard.
- [x] Resolve QR scans through a URL fragment and authenticated POST body so the bearer token is not sent in the URL or access logs.
- [x] Publish an installable PWA manifest, app icon, service-worker shell cache, and fragment-based QR resolution compatible with the phone camera.
- [x] Add an in-app camera QR scanner with authenticated token resolution and manual-entry fallback.
- [x] Add a durable IndexedDB offline mobile edit queue for condition, lifecycle, and location changes, with ordered synchronization and optimistic-concurrency conflict preservation.
- [x] Support controlled mobile edits, condition reports, and location updates with required reasons and role checks.
- [x] Record QR issuance and revocation actors, reasons, and timestamps.
- [x] Refresh canonical asset and Constellation state after authorized condition/location changes.

**Exit gate:** An authorized staff member can scan a label on a phone, view the correct asset, and submit an auditable update that is reflected in the visual map.

## M5 — Audit intelligence

- [x] Define an initial live audit scope across canonical assets, scanner observations, and explicit agent-to-asset links.
- [x] Compare scan observations with canonical assets through one-to-one, reason-bearing reconciliation links.
- [x] Compute explainable live findings for new/unmatched devices, repeated hostnames, never-observed agents, stale/missing linked devices, and staff-reported damaged assets.
- [x] Keep absence as a freshness signal rather than proof of loss; stale begins at 24 hours and missing at seven days.
- [x] Expose new, stale, missing, and damaged states in the Constellation and audit review page.
- [x] Add finding acknowledgement/resolution with append-only review history.
- [x] Define durable duplicate-investigation decision and event-history persistence (migration 0012).
- [x] Expose authenticated duplicate-investigation decision and history APIs; add reason-bearing dashboard outcome controls.
- [x] Build side-by-side candidate evidence comparison and expose investigation event history in the dashboard.
- [x] Add expiring, reason-bearing finding exceptions, manager-only creation/revocation, and append-only exception history.
- [x] Persist immutable audit run snapshots and expose authenticated create/list/retrieve APIs.
- [x] Add dashboard access to saved runs, snapshot evidence, finding review state, reason-bearing transitions, and append-only review history.
- [x] Flag shared hardware profiles across distinct scanner agents as low-severity human-review candidates; never auto-merge or label devices as duplicates from specifications alone.
- [x] Detect changed hardware profiles between the two latest observations, compare only fields known in both, and assign an explainable heuristic confidence/severity.

**Exit gate:** A test dataset containing new, missing, changed, duplicate, and unmatched devices produces correct, explainable findings and corresponding visual states.

## M6 — Synchronization and remote access

- [x] Record the single-authority LAN topology, client queue boundaries, delivery semantics, trust boundaries, and future remote-replication constraints in [the synchronization architecture](synchronization.md).
- [x] Implement server-enforced idempotency receipts for PWA mutation IDs, atomically committed with condition, lifecycle, and location changes.
- [x] Implement transactional domain-event outbox across inventory, discovery, staff identity, audit workflows, notifications, and reporting write paths.
- [x] Add immutable consumer inbox receipts, payload-hash deduplication, per-aggregate checkpoints, and a multi-instance-safe local archive consumer.
- [x] Expose authenticated synchronization backlog status for inventory managers and administrators.
- [x] Expose oldest pending event age and a 60-second stalled-consumer warning in the API and reporting dashboard.
- [x] Detect missing/inconsistent aggregate event versions and orphaned event streams; surface integrity warnings without automatically skipping events.
- [x] Add manager-authorized stream-metadata recovery guarded by contiguous immutable event history, expected-version concurrency checks, and an actor-attributed recovery event.
- [x] Emit staff bootstrap, creation, role-change, and deactivation events without credentials or session secrets.
- [x] Emit audit-run, finding-workflow, duplicate-investigation, and exception events in the originating transaction.
- [x] Emit report-schedule creation/pause/resume and scheduled-archive events in the originating transaction.
- [x] Emit notification read-receipt, report-export, and scheduled-archive access events transactionally.
- [x] Define optimistic-concurrency conflict policy; preserve conflicts for human review and prohibit automatic last-write-wins or device-driven canonical asset changes.
- Add authenticated remote access or optional remote sync endpoint only after a school-approved network and identity deployment decision.
- Test internet outages, reconnects, duplicate delivery, and partial failures.
- [x] Add PostgreSQL integration coverage for outbox rollback, concurrent aggregate version allocation, and competing consumers sharing durable inbox/checkpoints; wire it into CircleCI (execution evidence remains pending).
- [x] Keep the Constellation query-backed from canonical assets, accepted observations, and agent links; refresh it after PWA queue acknowledgements and during active scan runs.

**Exit gate:** LAN workflows remain available during internet loss and queued changes synchronize without silent data loss.

## M7 — Reports and operational intelligence

- [x] Add a print-ready inventory and audit management report that staff can save as PDF from the browser, including recent scanner activity and accepted/duplicate/rejected counts.
- [x] Add a controlled-field CSV export for the asset register.
- [x] Add CSV export for current audit findings with stable identifiers, severity, evidence fields, and timestamps.
- [x] Record immutable export audit events before asset CSV, audit CSV, and management PDF generation; restrict export-history access to inventory managers and administrators.
- [x] Add immutable maintenance and repair records with work type, description, performer/vendor, date, optional cost, authenticated APIs, and asset-detail history.
- [x] Add a persistent staff inbox for high/medium audit findings, per-user read receipts, related asset/agent links, and role-controlled acknowledgement/resolution through append-only finding history.
- [x] Add daily lifecycle-transition and latest-per-day audit-finding trend views to management reporting.
- [x] Add persistent interval-based scheduled report generation, immutable JSON archives, per-retrieval access history, and audited archive downloads.
- [x] Add operational overview summaries with direct links to audit evidence, staff notifications, network scan history, and management reports.

**Exit gate:** Management can generate reproducible reports whose figures can be traced to source records and audit scopes.

## M8 — Hardening and school pilot

- Perform LAN load and reliability tests.
- [x] Add checksum-verified PostgreSQL custom-format backups, retention, overlap protection, daily systemd scheduling, and non-destructive restore into a new database.
- [x] Add synthetic PostgreSQL backup/restore integration coverage for successful restore, checksum rejection, and existing-target protection; CircleCI execution evidence is pending.
- [ ] Perform and record a restore rehearsal; test upgrade/rollback.
- Review authentication, authorization, secrets, and agent update security.
- Validate usability with school staff.
- Document deployment, operations, and incident procedures.
- Run a controlled pilot before broad rollout.
- Performance-test the Constellation with 120+ assets and larger synthetic datasets; verify keyboard navigation, contrast, and reduced-motion support.

**Exit gate:** A documented pilot passes security, reliability, recovery, accessibility, visual consistency, and user-acceptance checks.

## Cross-cutting quality gates

Every milestone must include:

- Unit tests for domain rules.
- Integration tests for persistence and module boundaries.
- Negative tests for invalid or unauthorized requests.
- Structured diagnostics without leaking secrets or personal data.
- Migration and rollback considerations where persistence changes.
- Documentation updated alongside behaviour.
- Evidence from tests; no feature is marked complete solely because code compiles.
