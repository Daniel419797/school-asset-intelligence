# SAI server

The first executable host for the School Asset Intelligence kernel.

## Run locally

From the repository root:

```sh
cargo run --manifest-path crates/Cargo.toml -p sai-server
```

The server binds to `127.0.0.1:8080` by default. This is deliberately loopback-only. If `SAI_DATABASE_URL` is configured, startup connects to PostgreSQL, applies the inventory migrations, and registers the inventory persistence module. Without it, the host runs only the system module.

For a controlled school-LAN development session, explicitly bind to the host interface:

```sh
SAI_BIND_ADDRESS=0.0.0.0:8080 cargo run --manifest-path crates/Cargo.toml -p sai-server
```

Do not expose this initial host to an untrusted network. Scanner enrollment, TLS termination, staff account administration, and full deployment hardening are not implemented yet. Staff login/session endpoints and role-protected inventory operations are available when PostgreSQL is configured. Do not expose this development host to an untrusted network.

## Runtime endpoints

- `GET /health/live` — process liveness.
- `GET /health/ready` — readiness and registered module health.
- `GET /metrics` — Prometheus text metrics for process uptime and module readiness.
- `GET /api/v1/system/modules` — current module lifecycle states.
- `POST /api/v1/auth/login` — verify staff credentials and issue a 12-hour bearer session.
- `GET /api/v1/auth/me` — resolve the current authenticated staff principal.
- `POST /api/v1/auth/logout` — revoke the presented bearer session.
- `GET /api/v1/staff` — list staff accounts (administrator only).
- `POST /api/v1/staff` — create a staff account (administrator only; audited reason required).
- `PATCH /api/v1/staff/{staff_id}/role` — change a staff role (administrator only; audited reason required).
- `POST /api/v1/staff/{staff_id}/deactivate` — deactivate a staff account (administrator only; self-deactivation is rejected).
- `GET /api/v1/staff/{staff_id}/history` — read immutable staff-administration history (administrator only).
- `GET /api/v1/constellation` — authenticated data projection grouped by department and location; each node links to its canonical asset ID.
- `GET /api/v1/inventory/assets` — authenticated, searchable and paginated asset list.
- `POST /api/v1/inventory/assets` — create an asset (administrator or inventory manager).
- `GET /api/v1/inventory/assets/{asset_id}` — read one asset.
- `GET /api/v1/inventory/assets/{asset_id}/history` — read append-only asset history.
- `PATCH /api/v1/inventory/assets/{asset_id}/condition` — update condition (administrator, manager or technician).
- `PATCH /api/v1/inventory/assets/{asset_id}/lifecycle` — update lifecycle (administrator, manager or technician).

Configuration:

| Variable | Default | Purpose |
|---|---|---|
| `SAI_BIND_ADDRESS` | `127.0.0.1:8080` | Socket address to bind |
| `SAI_LOG_LEVEL` | `info` | Tracing filter |
| `SAI_DATABASE_URL` | unset | Optional PostgreSQL URL; enables inventory and identity modules and migrations |
| `SAI_BOOTSTRAP_ADMIN_EMAIL` | unset | First administrator email; only used while staff table is empty |
| `SAI_BOOTSTRAP_ADMIN_NAME` | `School Administrator` | First administrator display name |
| `SAI_BOOTSTRAP_ADMIN_PASSWORD` | unset | First administrator password (minimum 12 characters) |

The system module is a host-runtime capability, not an inventory-domain implementation.
