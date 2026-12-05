# SAI Web workspace

The first staff-facing Next.js application for School Asset Intelligence.

## Development

1. Start PostgreSQL and configure the Rust server using `SAI_DATABASE_URL`.
2. Configure the first administrator with `SAI_BOOTSTRAP_ADMIN_EMAIL` and `SAI_BOOTSTRAP_ADMIN_PASSWORD` before the first server start. The password must be at least 12 characters.
3. Start the Rust API from the repository root:

   ```sh
   cargo run --manifest-path crates/Cargo.toml -p sai-server
   ```

4. In `apps/web`, copy `.env.example` to `.env.local`, then set `SAI_API_BASE_URL` to the Rust API address.
5. Install dependencies and start Next.js:

   ```sh
   npm install
   npm run dev
   ```

Open `http://localhost:3000`.

## Security boundary

The browser never receives the Rust bearer token. The Next.js route handlers keep it in an HttpOnly, SameSite=Strict cookie and proxy authenticated requests server-to-server. Set `SAI_API_BASE_URL` only in the server environment. Use HTTPS for any shared or production deployment; the local development setup is not production-ready.

## Current functionality

- Staff sign-in and sign-out through the Rust identity API.
- HttpOnly cookie session handling and authenticated backend proxy routes.
- Device Constellation map grouped by department and location.
- Search and department/location filters.
- Accessible list alternative and canonical asset detail panel.
- Asset registration for administrators and inventory managers.
- Condition and lifecycle updates for authorized staff, each requiring an audit reason.
- Asset history timeline showing actor, action, reason, and timestamp.
- Append-only maintenance and repair records with work type, description, performer/vendor, date, and optional NGN cost.
- Device-local IndexedDB queue for offline condition, lifecycle, and location edits, with ordered synchronization and explicit conflict review.
- Administrator staff access page for account creation, role changes, deactivation, and immutable administration history.
- Candidate observation history and reason-bearing agent-to-asset reconciliation.
- Scanner agent enrollment/revocation, one-time token display, and device-location assignment.
- Live audit review page for new discoveries, repeated hostnames, never-observed/stale/missing linked devices, and damaged assets.\n- Print-ready inventory and audit report; staff can save it as PDF using the browser print dialog.

The installable PWA shell supports phone-camera QR scans, authenticated asset resolution, printable/revocable labels, and reason-bearing condition, lifecycle, and location edits. QR bearer tokens stay in URL fragments and are submitted in POST bodies, not URL paths. Mobile edits are stored in IndexedDB when offline or when the API is temporarily unavailable. On reconnection, the queue submits edits in order using the asset version captured at edit time; after a successful update, only the next queued edit for that asset is rebased to the returned server version. Concurrent changes by another staff member become visible conflicts and are never silently overwritten. Staff can review, retry synchronization, or explicitly remove queued conflicts at `/offline`. The Constellation combines canonical assets with the latest observation from each active scanner agent. New devices appear as unmatched candidates; staff can inspect observation history and manually link a candidate to one existing asset with an audited reason. Linked devices show online, stale (24 hours), and missing (7 days) states. Administrators can enroll and revoke agents from the Agent Fleet page.


See [mobile offline field operations](../../docs/mobile-offline-operations.md) and [maintenance records](../../docs/maintenance-records.md) for operational behaviour and limitations.
