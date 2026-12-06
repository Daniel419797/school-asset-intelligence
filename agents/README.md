# Endpoint agents

This workspace contains endpoint-side components that run on managed school devices.

- `windows-scanner/` — Windows hardware observation agent with a durable SQLite outbox, idempotent LAN submission, machine-scoped DPAPI token protection, and 15-minute batch check-in and six-hour standalone scan Task Scheduler integration.

The endpoint workspace is separate from the server workspace under `crates/`. Build it with:

```sh
cargo build --manifest-path agents/Cargo.toml --release --workspace
```

The scanner's current collection allowlist is intentionally narrow. Do not add serial numbers, MAC addresses, user data, or other persistent identifiers without an explicit necessity, retention, and access review.
