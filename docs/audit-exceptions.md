# Time-bounded audit finding exceptions

An exception records that an authorized manager has temporarily accepted or is tracking a known finding. It does not remove, rewrite, hide, or downgrade the underlying audit finding. Findings remain visible in live and saved audit views.

## Rules

- Administrators and inventory managers can create, renew, and revoke exceptions.
- All staff can read current exception state and its history.
- A reason of 1–500 characters and a future expiry timestamp are mandatory.
- Expired exceptions are inactive automatically; no scheduled cleanup is required.
- Renewing an expired or revoked exception creates a new active period and preserves the original creation actor and timestamp.
- Revocation requires a reason.
- Exception events are append-only and record the actor, action, reason, expiry, and timestamp.

## API

- `POST /api/v1/audit/exceptions` — create or renew an exception. Body: `finding_key`, `reason`, `expires_at`.
- `GET /api/v1/audit/exceptions/{finding_key}` — retrieve current state, including computed `is_active`.
- `GET /api/v1/audit/exceptions/{finding_key}/history` — retrieve immutable events.
- `POST /api/v1/audit/exceptions/{finding_key}/revoke` — revoke an active exception. Body: `reason`.

The dashboard exposes exception state, expiry, reason, renewal, revocation, and history from the audit findings page.

## Persistence

Migration `0013_audit_finding_exceptions.sql` creates the current-state and event tables. Event updates and deletes are rejected by a database trigger. Expiry is evaluated at read time against the database clock; an expired row may remain stored with status `active`, but its computed `is_active` is false.
