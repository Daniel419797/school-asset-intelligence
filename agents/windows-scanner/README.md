# Windows scanner agent

A lightweight Rust process that inventories the local machine, stores observations in a durable SQLite outbox, and submits them to the School Asset Intelligence server over the school LAN.

## Build

From the repository root:

```sh
cargo build --manifest-path agents/Cargo.toml --release -p sai-windows-scanner
```

The executable is produced at `agents/target/release/sai-scanner.exe` when built on Windows.

## Configuration

Set these environment variables for the scanner process:

- `SAI_SERVER_URL` — server base URL, for example `http://192.168.1.10:8080` on a trusted school LAN or an HTTPS URL.
- `SAI_AGENT_TOKEN` — one-time enrolled agent credential. Never put it in source control or command-line arguments.
- `SAI_ALLOW_INSECURE_LAN=true` — optional development-only override for plain HTTP on a trusted isolated test LAN.
- `SAI_AGENT_QUEUE_PATH` — optional SQLite outbox path. On Windows the default is under `%ProgramData%\SchoolAssetIntelligence\queue.sqlite`.

The agent refuses plain HTTP to non-loopback hosts by default. For an isolated test LAN only, an administrator can explicitly set `SAI_ALLOW_INSECURE_LAN=true`; this exposes bearer credentials to network interception and must not be used for production or untrusted networks. Configure HTTPS and secure secret storage before broad rollout. The current environment-variable token source is a development/bootstrap mechanism; Windows DPAPI-backed secret storage and managed installation are still required before broad rollout.

## Commands

- `sai-scanner scan` — collect one local observation, persist it, then attempt synchronization.
- `sai-scanner sync` — deliver all queued observations.
- `sai-scanner run` — scan and synchronize every six hours while the process remains running.

A failed network request does not discard queued observations. Scan-run UUIDs and observation idempotency UUIDs are persisted before network transmission. Retried requests therefore do not create duplicate observations.

## Collected fields

Hostname, operating-system name/version, CPU model, total physical memory, and total storage capacity. Manufacturer/model are left empty in this initial cross-platform build. Serial numbers, MAC addresses, hardware UUIDs, user accounts, documents, browser data, screenshots, keystrokes, and network traffic are not collected.

The agent reports observations as untrusted discovery evidence. It never creates or changes canonical inventory assets.
