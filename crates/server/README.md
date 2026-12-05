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

The initial host does not terminate TLS. For a school-LAN pilot, place it behind a TLS reverse proxy or use an isolated test network with the scanner's explicit insecure-LAN override. Do not expose this development host directly to an untrusted network. Staff login, administrator account management, inventory operations, and scanner enrollment/ingestion are available when PostgreSQL is configured. Password recovery, remote access hardening, and production deployment controls remain outstanding.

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
- `GET /api/v1/constellation` — authenticated data projection grouped by department and location; includes canonical asset nodes and unmatched latest scanner candidates.
- `GET /api/v1/audit/findings` — compute live new/duplicate/stale/missing/never-observed/damaged findings.
- `GET /api/v1/notifications` — list authenticated staff notifications generated from saved high/medium-severity audit findings.
- `GET /api/v1/reports/trends?days=30` — read daily lifecycle transitions and the latest saved audit snapshot per day.
- `GET /api/v1/reports/schedules` / `POST /api/v1/reports/schedules` — list schedules (staff) or create schedules (manager/admin).
- `PATCH /api/v1/reports/schedules/{schedule_id}/enabled` — pause or resume a schedule (manager/admin).
- `GET /api/v1/reports/scheduled-runs` / `GET /api/v1/reports/scheduled-runs/{run_id}` — list archive summaries or retrieve a JSON snapshot; retrieval is access-audited.
- `GET /api/v1/reports/archive-access` — read immutable archive retrieval history (manager/admin).
- `POST /api/v1/notifications/{notification_id}/read` — persist a per-user read receipt.
- `POST /api/v1/audit/findings/workflow` — acknowledge, resolve, or reopen a persisted finding with role checks and a required reason.
- `GET /api/v1/audit/findings/{finding_key}/history` — read immutable acknowledgement/resolution history.
- `GET /api/v1/agents` — list scanner agents (administrator only).
- `POST /api/v1/agents` — enroll an agent; the random token is returned once (administrator only).
- `POST /api/v1/agents/{agent_id}/revoke` — revoke an agent (administrator only).
- `POST /api/v1/agents/{agent_id}/link` — manually reconcile a scanner agent to one canonical asset (administrator or inventory manager).
- `DELETE /api/v1/agents/{agent_id}/link` — remove an active link with a reason; immutable history remains.
- `GET /api/v1/agents/{agent_id}/observations` — inspect observation history.
- `POST /api/v1/agent/scans` — create or resume a scan run (agent token).
- `POST /api/v1/agent/scans/{scan_run_id}/observations` — submit up to 100 observations (agent token).
- `POST /api/v1/agent/scans/{scan_run_id}/complete` — complete a scan run (agent token).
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
| `SAI_DATABASE_URL` | unset | Optional PostgreSQL URL; enables inventory, identity, and discovery modules and migrations |
| `SAI_BOOTSTRAP_ADMIN_EMAIL` | unset | First administrator email; only used while staff table is empty |
| `SAI_BOOTSTRAP_ADMIN_NAME` | `School Administrator` | First administrator display name |
| `SAI_BOOTSTRAP_ADMIN_PASSWORD` | unset | First administrator password (minimum 12 characters) |

The system module is a host-runtime capability, not an inventory-domain implementation.
