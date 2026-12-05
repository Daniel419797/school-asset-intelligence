# Synchronization architecture and trust boundaries

**Status:** Protocol decision recorded; cross-site replication is not implemented.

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

## 6. Future remote synchronization boundary

Cross-campus or cloud synchronization is intentionally not enabled yet. It requires a separately approved deployment decision covering network ownership, data residency, identity, TLS termination, firewall/VPN policy, key rotation, recovery objectives, and who operates the remote endpoint.

If a remote replica is later required, use a transactional server-side outbox with immutable event IDs, aggregate IDs, aggregate versions, schema versions, timestamps, and causation/correlation IDs. Consumers maintain durable inbox deduplication and per-stream checkpoints. Checkpoints advance only in the same transaction that applies the event. Events are delivered at least once; consumers must be idempotent. Schema evolution must be explicit and versioned.

Do not replicate browser IndexedDB or agent SQLite databases directly. Do not allow two sites to independently edit the same canonical asset without an explicit conflict-resolution and ownership model. A remote read replica must be read-only until that model exists.

## 7. Implementation status

Implemented:
- Server-enforced, immutable idempotency receipts for PWA condition, lifecycle, and location mutations, committed atomically with the canonical asset result.
- Agent SQLite outbox persisted before network delivery, stable observation UUIDs, server-side duplicate detection, and retry/backoff.
- PWA IndexedDB queue for condition, lifecycle, and location edits, ordered replay, optimistic concurrency, and conflict preservation.
- Authenticated server APIs, role checks, reason-bearing mutation history, and server-side canonical read models.

Not yet implemented:
- Transactional domain-event outbox, consumer inbox, and replication checkpoints.
- Transactional domain-event outbox, consumer inbox, and replication checkpoints.
- Remote synchronization endpoint or multi-site replication.
- Automated outage/reconnect, duplicate-delivery, and partial-failure integration tests.

The current system is a single-authority LAN application with resilient client queues, not a distributed multi-master platform.
