# Mobile offline field operations

## Scope

The staff PWA supports reason-bearing edits to asset condition, lifecycle, and physical location. These edits are available to administrators, inventory managers, and technicians according to the server's role checks.

## Local queue

When the browser is offline, or the API returns a server error, the edit is stored in IndexedDB on that browser and device. The record contains the asset ID, mutation type and value, staff-entered reason, the asset's `updated_at` version observed when the edit was prepared, and a local creation timestamp. It does not contain a bearer session token.

Queued edits are device-local. They are not visible to other staff until the browser reconnects and successfully submits them. The service worker caches the application shell; it does not cache authenticated API responses.

## Synchronization and concurrency

The synchronization manager retries when connectivity returns and when the application becomes visible. It processes pending edits in creation order and reads the queue again after each request.

A successful API response supplies the canonical asset's new `updated_at` value. Only the next queued edit for that same asset, if it was based on the previous version, is rebased to that new version. This preserves a staff member's ordered offline edits without bypassing optimistic concurrency against changes made by another staff member.

A conflict or other non-retryable client response is retained with its error and marked for review. Authentication failures and server/network failures pause synchronization without deleting pending edits. The queue page at `/offline` shows pending edits and conflicts; staff can open the asset for review and explicitly remove a local entry. Removing a conflict does not reverse any server-side change.

## Operational limitations

- IndexedDB is scoped to the browser profile and device. Clearing site data, uninstalling the browser, or losing the device can remove unsynchronized edits.
- Staff must sign in again if the session expires before synchronization; queued edits remain local.
- A network request that commits on the server but loses its response may be surfaced as a version conflict on retry. Staff must review the canonical asset rather than assuming the request failed.
- Background synchronization is best-effort. The queue retries when the PWA is open, online, or made visible; it is not a guaranteed operating-system background task.
- The school should retain its normal physical inspection and asset-history procedures. Offline queue presence is not proof that an edit reached the central inventory.

## Field procedure

1. Sign in while connected and open the asset using its QR label or the Constellation.
2. Record the condition, lifecycle, or location change and provide a reason.
3. If the device is offline, confirm the local-save notice. Do not clear browser data while edits are queued.
4. When connected again, open the application and allow synchronization to run.
5. Review any conflict in **Offline change queue** and compare it with the current asset record before entering a corrected update.
