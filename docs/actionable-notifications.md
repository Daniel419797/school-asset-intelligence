# Actionable staff notifications

The notification inbox is a persistent operational view over immutable audit evidence. It is not a separate source of truth for device condition or finding resolution.

## Generation

When an inventory manager or administrator saves an audit snapshot, the audit transaction promotes high- and medium-severity findings into `staff_notifications`. Low-severity informational findings remain available in the audit workspace but do not create inbox noise.

A finding key is unique in the inbox. Repeated snapshots of the same stable finding do not create duplicate alerts. The notification stores the evidence payload and the audit run that first raised it, so the inbox remains useful even when the live audit changes later.

## Staff experience

- All authenticated staff can view the inbox.
- Read receipts are stored per staff member; one person's read state does not clear another person's unread alert.
- Notifications link to the related inventory asset and scanner agent records when those identifiers exist.
- Each notification exposes the current finding workflow state.
- Staff roles permitted to update asset condition can acknowledge findings. Inventory managers and administrators can resolve or reopen them.
- A required reason is recorded through the existing append-only audit finding event history. The inbox links to that same history rather than maintaining a second resolution log.

## API

- `GET /api/v1/notifications?limit=50` lists the authenticated staff member's inbox (maximum 100).
- `POST /api/v1/notifications/{notification_id}/read` creates an idempotent per-user read receipt.
- Existing `POST /api/v1/audit/findings/workflow` performs acknowledgement, resolution, and reopening with role checks and a reason.
- Existing `GET /api/v1/audit/findings/{finding_key}/history` returns the append-only decision history.

The Next.js application exposes these through `/api/notifications` and `/api/notifications/{id}/read`; the staff interface is at `/notifications`.

## Operational boundary

Notifications are generated when a saved audit snapshot is created. Merely viewing live findings does not write inbox records. The first saved snapshot after migration 0017 is therefore the initial population event. A future scheduled-audit worker can create snapshots automatically; scheduled generation is not part of this feature yet.

Migration `0017_staff_notifications.sql` must be applied before deploying the API changes. Database integration tests and CircleCI validation remain part of the planned post-build validation pass.
