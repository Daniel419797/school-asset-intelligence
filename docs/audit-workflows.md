# Audit runs and finding review

Audit findings have two views:

- `GET /api/v1/audit/findings` computes the current live view.
- Persisted runs preserve the exact finding payloads and counts observed at a point in time.

All endpoints require a staff bearer session unless noted otherwise.

## Audit runs

Create a snapshot (administrator or inventory manager):

```http
POST /api/v1/audit/runs
Authorization: Bearer <staff-session>
```

The response contains the immutable run metadata and the findings captured in that run.

List recent runs:

```http
GET /api/v1/audit/runs?limit=25
Authorization: Bearer <staff-session>
```

The limit is clamped to 1–100. Retrieve a historical snapshot:

```http
GET /api/v1/audit/runs/<run-id>
Authorization: Bearer <staff-session>
```

Historical retrieval does not recompute findings. Audit runs and their finding evidence are protected against update and deletion at the database layer.

## Finding review

A finding must exist in at least one persisted audit run before it can be reviewed. The finding key is the stable `id` returned in the finding payload.

Update review state:

```http
POST /api/v1/audit/findings/workflow
Authorization: Bearer <staff-session>
Content-Type: application/json

{
  "finding_key": "new-device:<agent-uuid>",
  "status": "acknowledged",
  "reason": "Assigned to the laboratory technician for physical verification."
}
```

Supported states are `acknowledged`, `resolved`, and `open` (reopened). A non-empty reason of at most 500 characters is required.

- Administrators and inventory managers can acknowledge, resolve, and reopen.
- Technicians can acknowledge findings.
- Viewers can read review state and history but cannot change it.
- Repeating the current state is idempotent and does not create a duplicate event.
- Invalid transitions return a conflict; unknown or never-persisted finding keys return not found.

Read the current workflow state:

```http
GET /api/v1/audit/findings/<url-encoded-finding-key>/workflow
Authorization: Bearer <staff-session>
```

Read append-only review history:

```http
GET /api/v1/audit/findings/<url-encoded-finding-key>/history
Authorization: Bearer <staff-session>
```

Every actual transition records the staff actor, action, reason, and timestamp. Review events cannot be updated or deleted through ordinary database operations.

## Current boundary

This is the persistence and API foundation. The staff audit page still needs to surface saved runs and review state/history in its interface. Duplicate-device investigation and exception handling remain separate follow-up work. CircleCI is the required CI provider and validation is an active acceptance gate. A complete green run on the current main head is required; historical green runs do not satisfy this gate.

## Staff dashboard

The `/audit` page provides:

- A live findings view and a selector for the 50 most recent persisted runs.
- Snapshot creation for administrators and inventory managers.
- Historical evidence retrieval without recomputing the selected run.
- Finding status and latest review reason.
- Role-gated acknowledgement, resolution, and reopening controls.
- Append-only review history, including actor ID, action, reason, and timestamp.

Live findings are read-only until saved as an audit run. This ensures that every review action is attached to a durable finding key and a persisted evidence record. The dashboard uses same-origin Next.js API proxies; the backend staff session remains in the HttpOnly cookie and is not exposed to browser JavaScript.
