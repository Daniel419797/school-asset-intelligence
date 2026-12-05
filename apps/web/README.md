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
- Administrator staff access page for account creation, role changes, deactivation, and immutable administration history.
- Scanner agent enrollment/revocation, one-time token display, and device-location assignment.

The Constellation now combines canonical registered assets with the latest observation from each active scanner agent. Newly discovered devices appear as unmatched candidate nodes and are never automatically promoted into inventory. Administrators can enroll and revoke scanner agents from the Agent Fleet page. Live scan progress, reconciliation, QR workflows, and mobile field operations remain in progress.
