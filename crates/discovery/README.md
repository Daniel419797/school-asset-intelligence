# Discovery domain

This crate owns scanner-agent enrollment, revocation, scan runs, and raw device observations.

## Agent trust

- Every scanner installation receives a unique 256-bit random bearer token.
- Only the SHA-256 token hash is stored in PostgreSQL.
- The raw token is returned once during enrollment.
- Revoked agents are rejected immediately.
- Agent enrollment and revocation are administrator-controlled and require a reason.
- The server never accepts a staff session as an agent credential.

## Initial observation allowlist

The first observation schema deliberately limits collection to:

- Hostname.
- Manufacturer and model when the platform provides them.
- Operating-system name and version.
- CPU model string.
- Total physical memory in bytes.
- Total fixed storage capacity in bytes.
- Observation timestamp and an agent-generated idempotency UUID.

The scanner does not collect serial numbers, MAC addresses, hardware UUIDs, user accounts, documents, browser history, screenshots, keystrokes, or network traffic. Additional identifiers require a separate necessity and retention review.

## Delivery semantics

Agents create a scan run using a stable external run UUID. Repeating the same request returns the existing run. Each observation carries an idempotency UUID unique to the agent. Duplicate submissions with identical payloads have no second effect. Reusing an idempotency key with changed payload data is rejected. Batches expose accepted, duplicate, and rejected counts; one malformed observation does not silently make the entire batch appear successful.

The Constellation displays the latest observation from each active agent as a distinct unmatched candidate, grouped under the agent's assigned department and location. Staff can manually reconcile an enrolled agent to one canonical asset. The active relationship is one-to-one; each link and unlink operation requires a reason and writes an immutable history event. Linked assets become stale after 24 hours and missing after seven days without a new observation. Observations remain evidence only and are never automatically promoted or matched.
