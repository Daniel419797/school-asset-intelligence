# Synchronization architecture and trust boundaries

**Status:** Single-authority synchronization infrastructure implemented; cross-site transport and multi-master replication are intentionally not enabled.

## 1. Deployment topology

The first supported deployment is a single authoritative SAI server and PostgreSQL database on the school's trusted LAN. Staff browsers/PWAs and enrolled Windows agents connect to that authority. The database is the source of truth for canonical assets, staff changes, scan runs, observations, audit findings, and reports.

The current offline mechanisms are separate local queues, not a distributed multi-master database:

- The Windows agent persists hardware observations in its local SQLite outbox before attempting network delivery.
- The staff PWA persists reason-bearing asset edits in browser IndexedDB.
- Both queues retain work while disconnected and retry when connectivity returns.
- Canonical asset mutations remain server-authoritative and use optimistic concurrency.

A browser queue is scoped to one browser profile/device. It is not shared with another staff member and is not a backup. An agent queue is scoped to one installed agent identity.

## 2. Trust boundaries

1. **Agent to SAI API:** each enrolled agent authenticates with its own revocable credential. The API validates the agent principal, payload schema, observation clock window, batch size, and idempotency key. Use TLS whenever traffic crosses a network that is not physically and administratively controlled by the school.
2. **PWA to SAI API:** staff authenticate through the existing session mechanism. The server authorizes every mutation by role and records the actor and required reason. Browser storage is untrusted input; queue records never confer authorization.
3. **SAI service to PostgreSQL:** only the service identity should reach the database. The database is not exposed to staff or agent networks.
4. **LAN to remote network:** the LAN is not treated as an identity boundary. Remote access is not enabled by this design; any future gateway must authenticate users/devices independently and expose only the required API surface.
5. **Release pipeline to agent:** signed agent releases must be verified against an independently provisioned publisher identity. Update instructions from an agent or server response must never be executed as commands.

## 3. Delivery semantics and idempotency

Delivery is **at least once**. Clients may retry after timeouts because a request can commit while its response is lost. The server must make retries safe.

- Agent observations use a stable UUID idempotency key per observation. Reuse with an identical payload is counted as a duplicate; reuse with different content is rejected.
- PWA condition, lifecycle, and location edits use the IndexedDB entry UUID. The receipt is committed atomically with the asset update (including no-op updates); identical retries return the original asset response, while reuse with different content returns a conflict. Receipts are immutable and currently have no automatic expiry, so retention/cleanup policy must be set before long-term production operation.
- PWA mutations carry their stable local UUID to the server as an idempotency key. The server scopes receipts to staff principal and operation, binds each key to a SHA-256 request hash, serializes concurrent retries with a transaction-scoped advisory lock, and stores the canonical asset response in the same transaction as the asset mutation.
- Idempotency records must be scoped to the authenticated principal and operation, bind a canonical request hash, and retain the original response/result. A repeated key with a different request hash is a conflict, never a new mutation.
- A mutation receipt and its domain mutation must commit atomically. Do not acknowledge or delete a local queue item until the server confirms the committed result.
- Retention for idempotency receipts must exceed the maximum supported offline retry window; the initial production value must be chosen and documented before deployment.

## 4. Conflict policy

The canonical database wins over stale local state; the server must not silently apply last-write-wins.

- Asset edits require the version observed when the edit was prepared (expected_updated_at).
- A version mismatch is a conflict requiring a human to inspect the current asset and decide what to submit next.
- Sequential edits created on the same device may advance the next queued edit to the version returned by the previous successful edit. This is a narrow local rebase, not permission to overwrite another staff member's change.
- Hardware observations are append-only facts about what an agent observed at a time. They do not overwrite canonical asset identity, department, location, condition, or lifecycle.
- Agent-to-asset reconciliation remains an explicit staff decision with a reason. Duplicate profiles are review candidates, not automatic merge instructions.
- Revocation and account deactivation take precedence over queued work. A revoked agent or unauthorized staff session cannot flush a queue.

## 5. Reconnect and recovery sequence

1. Client establishes connectivity to the configured authoritative SAI origin.
2. Client authenticates; if authentication fails, it retains queued work and pauses.
3. Client submits the oldest due item with its stable idempotency key and original concurrency version.
4. Server validates authorization, request hash, and concurrency; it commits the domain change and idempotency receipt atomically.
5. Client removes only the acknowledged item. A duplicate response is treated as acknowledgement only when it represents the same request hash and original result.
6. A conflict is retained for review. Network, server, and authentication failures pause the queue without deleting entries.
7. The Constellation is refreshed from canonical server read models after successful synchronization; local pending items must never be displayed as centrally committed state.

## 6. Transactional event delivery

The server now writes a versioned domain-event outbox in the same PostgreSQL transaction as the originating domain change. The current event coverage follows the application's current canonical inventory, discovery, identity, audit, notification, and reporting write paths:

- `asset.created`, `asset.condition_changed`, `asset.location_changed`, and `asset.lifecycle_changed` carry the resulting canonical asset snapshot.
- `asset.maintenance_recorded` carries the asset snapshot and immutable maintenance record.
- `asset.qr_issued` and `asset.qr_revoked` carry QR token identifiers and action metadata only; bearer token material and token hashes are never published.
- `discovery.agent_enrolled`, `discovery.agent_revoked`, `discovery.agent_linked`, and `discovery.agent_unlinked` carry safe scanner registry/reconciliation metadata; agent credentials are never published.
- `discovery.scan_started`, `discovery.scan_completed`, and `discovery.observation_recorded` carry scan lifecycle and accepted observation evidence.
- `discovery.scan_batch_created`, `discovery.scan_job_leased`, `discovery.scan_job_completed`, and `discovery.scan_job_failed` carry coordinated batch and per-agent job lifecycle; job events are appended with the lease/completion transaction.
- `identity.staff_bootstrapped`, `identity.staff_created`, `identity.staff_role_changed`, and `identity.staff_deactivated` carry staff identity metadata only; password hashes and session tokens are never published.
- `audit.run_created`, `audit.finding_workflow_updated`, `audit.duplicate_investigation_updated`, and finding-exception events preserve audit snapshots and human review decisions.
- `reports.schedule_created`, `reports.schedule_enabled`, `reports.schedule_paused`, and `reports.scheduled_run_archived` preserve scheduled-report lifecycle and archive metadata.
- `notifications.read`, `reports.export_recorded`, and `reports.archive_accessed` preserve staff receipt and export/access audit facts.

Each event has an immutable UUID, aggregate type/ID, per-aggregate monotonic version, event type, schema version, occurrence timestamp, actor, causation ID, correlation ID, and JSON payload. The aggregate version is allocated transactionally under the aggregate stream row lock. A rolled-back domain mutation therefore cannot leave a published event, and concurrent changes to one aggregate cannot publish versions out of order.

The server runs the `local_archive` consumer. For each aggregate it selects only the next version, writes an immutable inbox receipt with a payload hash, and advances that consumer's checkpoint in the same transaction. Before selecting new work, it verifies every existing checkpoint against its inbox: receipt versions must form a complete sequence from 1 through `last_version`, and the final receipt must reference `last_event_id`. It also recomputes the SHA-256 envelope hash for each checkpoint's terminal receipt and compares it with the immutable inbox hash; a mismatch fails closed. This steady-state check validates one receipt per aggregate checkpoint rather than rescanning the entire unbounded inbox on every worker poll. An inconsistent checkpoint or terminal receipt causes processing to stop with an actionable validation error; the worker does not skip ahead or attempt an automatic checkpoint repair. A consumer-wide PostgreSQL advisory lock serializes checkpoint advancement across server instances; row locks and the unique inbox constraints provide additional protection. If processing fails or the process stops before commit, the receipt and checkpoint both roll back and the event remains pending. Delivery is at least once; the inbox gives each consumer exactly-once database acknowledgement semantics. On graceful server shutdown, the worker receives a cooperative stop signal, completes its in-flight `process_next` database operation, and checks for shutdown before starting another event; the server awaits the worker rather than aborting it. Events not yet processed remain in PostgreSQL for the next server start. A hard process or host failure can still interrupt the operation, in which case PostgreSQL rolls back the open transaction and the event remains eligible for retry.

Inventory managers and administrators can inspect the consumer backlog through `GET /api/v1/sync/status`. The response includes the oldest unprocessed event timestamp, its age in seconds, a `stalled` signal when the oldest pending event is at least 60 seconds old, and an `integrity_issues` count. Integrity checks compare each stream's persisted event count and version range with its declared `current_version`, detect events without a stream row, and recompute every event's SHA-256 envelope hash to identify payload or metadata tampering. Hash-mismatch diagnostics report the affected aggregate and the first/last mismatched event versions; these streams are never eligible for automatic metadata recovery. A non-zero count indicates a sequence gap, orphaned stream, or event-integrity failure that requires investigation before the next-version worker or recovery workflow can be trusted. The reporting dashboard surfaces this as a separate critical warning. The response also includes up to 20 `integrity_streams` diagnostic records with aggregate type/ID, issue classification, declared current version, stored event count, and observed first/last versions. The count remains total even when more than 20 streams are affected; the dashboard states when the detail list is truncated. Operators must investigate the affected database history and restore/rebuild from an authoritative backup or an explicitly reviewed repair procedure; the worker never skips a missing version automatically. The archive consumer records durable processing receipts; it is not a remote transport and does not create a second writable asset database. Additional consumers can maintain independent inboxes and per-aggregate checkpoints. Each domain event also has a database-computed SHA-256 envelope hash, backfilled for existing events and recomputed on every insert. The hash covers the complete event envelope, including actor and causation metadata and JSON payload. Stream recovery recomputes and verifies every event hash before trusting a contiguous history; a mismatch blocks recovery. The append-only database trigger remains the primary write guard, while the digest provides tamper evidence if that guard is bypassed.

For a stream whose immutable events are complete and contiguous from version 1 through N, an inventory manager can use `POST /api/v1/sync/recover-stream` to reconstruct only the `domain_event_streams.current_version` metadata. The request includes the version observed during inspection and a reason; a stale expected version is rejected. The repair and a staff-attributed `sync.stream_metadata_repaired` event commit atomically. Event rows, inbox receipts, and checkpoints are never edited or deleted. Streams with no events or any version gap are rejected and require manual investigation/restore; the operation never fabricates missing events or skips a checkpoint.

The domain-event log and consumer inbox are append-only and currently have no automated retention/compaction policy. Plan database growth, encrypted off-host backups, and a retention policy before long-term production operation. Event payloads can include hostnames, hardware details, staff reasons, and institutional locations; keep the database on the trusted server boundary and protect backups accordingly. Schema version 1 is emitted today; future consumers must reject or explicitly upcast unsupported versions.\n\nThe Constellation is a query-backed read model over canonical assets, accepted observations, and agent links; it has no independently mutable projection table that can drift. The PWA refreshes canonical state after queue acknowledgements, and active scanner runs refresh the Constellation from persisted observations. Before adding another synchronized domain, its mutation must append a versioned event in the same transaction; direct SQL writes outside the instrumented application paths are not automatically captured.

## 7. Future remote synchronization boundary

Cross-campus or cloud synchronization is intentionally not enabled yet. It requires a separately approved deployment decision covering network ownership, data residency, identity, TLS termination, firewall/VPN policy, key rotation, recovery objectives, and who operates the remote endpoint.

If a remote replica is later required, use a transactional server-side outbox with immutable event IDs, aggregate IDs, aggregate versions, schema versions, timestamps, and causation/correlation IDs. Consumers maintain durable inbox deduplication and per-stream checkpoints. Checkpoints advance only in the same transaction that applies the event. Events are delivered at least once; consumers must be idempotent. Schema evolution must be explicit and versioned.

Do not replicate browser IndexedDB or agent SQLite databases directly. Do not allow two sites to independently edit the same canonical asset without an explicit conflict-resolution and ownership model. A remote read replica must be read-only until that model exists.

## 8. Implementation status

Implemented:
- Server-enforced, immutable idempotency receipts for PWA condition, lifecycle, and location mutations, committed atomically with the canonical asset result.
- Agent SQLite outbox persisted before network delivery, stable observation UUIDs, server-side duplicate detection, and retry/backoff.
- PWA IndexedDB queue for condition, lifecycle, and location edits, ordered replay, optimistic concurrency, and conflict preservation.
- Authenticated server APIs, role checks, reason-bearing mutation history, and server-side canonical read models.

Implemented:
- Transactional event outbox for asset/maintenance/QR changes, scanner enrollment/revocation/linking and scan evidence, staff identity changes, audit runs/reviews/duplicate investigations/exceptions, notification read receipts, report schedules/archives, report exports, and archive access.
- Immutable per-aggregate event versions and schema-versioned event envelopes.
- Durable consumer inbox receipts, payload hashes, per-aggregate checkpoints, and a multi-instance-safe local archive worker.
- Authenticated synchronization backlog/status endpoint with per-stream diagnostics for version gaps, orphaned event streams, and SHA-256 envelope hash mismatches.
- Manager-authorized recovery of missing or incorrect stream metadata only when immutable event history proves a contiguous sequence and every event envelope passes its SHA-256 integrity check; the repair is actor-attributed and transactionally recorded.

Test coverage added (CircleCI execution pending):
- PostgreSQL integration test for transactional outbox rollback.
- Concurrent writers allocating gap-free aggregate versions.
- Competing server consumers sharing an inbox/checkpoint without duplicate acknowledgement.
- Rejection of a checkpoint that claims progress beyond a gapped inbox receipt history.
- Rejection of a checkpoint whose terminal inbox payload hash does not match its immutable source event.
- Rejection of stream recovery when a contiguous event history contains a tampered envelope hash.
- Detection and dashboard reporting of tampered event hashes without invoking recovery.

Not yet implemented:
- Remote synchronization endpoint or multi-site replication.
- End-to-end client outage/reconnect and partial-failure integration tests.


The current system is a single-authority LAN application with resilient client queues, not a distributed multi-master platform.
