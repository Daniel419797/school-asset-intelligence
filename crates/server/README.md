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

Do not expose this initial host to an untrusted network. Scanner authentication, inventory HTTP commands, TLS termination, and role enforcement on inventory routes are not implemented yet. Staff login, session resolution, and logout are available when PostgreSQL is configured. The inventory persistence layer is not exposed as an unauthenticated write API.

## Runtime endpoints

- `GET /health/live` — process liveness.
- `GET /health/ready` — readiness and registered module health.
- `GET /metrics` — Prometheus text metrics for process uptime and module readiness.
- `GET /api/v1/system/modules` — current module lifecycle states.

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
