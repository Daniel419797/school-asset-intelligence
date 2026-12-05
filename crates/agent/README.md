# SAI Windows Discovery Agent

The sai-agent executable collects a deliberately small hardware inventory snapshot and submits it to a School Asset Intelligence server using an enrolled agent token.

## Collection allowlist

- Hostname
- Operating-system name and version
- CPU model string
- Total physical memory
- Total disk capacity

On Windows, manufacturer and device model are collected from the read-only `Win32_ComputerSystem` CIM provider when firmware values are usable. Generic placeholders and unavailable values remain unset. Other operating systems leave these Windows-specific fields unset.

The agent does not collect usernames, documents, browser data, installed application lists, network traffic, MAC addresses, IP addresses, or serial numbers.

## Build

From the repository root:

```powershell
cargo build --release --manifest-path crates/Cargo.toml -p sai-agent
```

## Configure and run

```powershell
$env:SAI_SERVER_URL = "http://192.168.1.10:8080"
$env:SAI_AGENT_TOKEN = "<agent-enrollment-token>"
$env:SAI_AGENT_STATE_DB = "$env:ProgramData\SchoolAssetIntelligence\agent.db"
.\sai-agent.exe
```

The parent directory for SAI_AGENT_STATE_DB must exist and be writable. Keep the token private and use a different enrollment token for every computer.

## Reliability boundary

Observations are written to SQLite with WAL and full synchronous durability before any network request, so a server outage does not prevent local collection. Retries retain the same observation idempotency key. The server treats an identical retry as a duplicate and rejects reuse of a key with different data.

The executable performs one scan per invocation. The Windows deployment script installs a SYSTEM scheduled task (15-minute default cadence) that checks for queued batch jobs on each run. It is not yet a Windows service and has no tray interface. Pending outbox records use a durable exponential retry schedule: 15 seconds initially, doubling with 0–15 seconds of jitter; the combined delay is capped at 15 minutes. The next retry is persisted before network I/O, so a process crash does not reset the backoff. Existing SQLite queues are upgraded in place. Rejected records remain retained with the server-provided reason; run `sai-agent.exe --status` locally to inspect pending/rejected counts and the first 100 rejection reasons without contacting the server.

The agent requires a reachable SAI server for job polling, scan-run creation, and completion. The durable queue is a local safety net for observations, not a substitute for enrollment or server-side scan lifecycle. Coordinated batches use pull-based job leases; an offline computer claims its job on a later scheduled check-in.

## Security

- Use a dedicated least-privilege Windows service account when service installation is added.
- Restrict server access to the school LAN/VLAN and use HTTPS on untrusted networks.
- Do not distribute one enrollment token across multiple computers.
- Protect the SQLite state file and enrollment token with Windows ACLs.


## Windows hardware identity

On Windows, the scanner makes a read-only CIM query against `Win32_ComputerSystem`
to collect SMBIOS-backed manufacturer and model values. The PowerShell command is
static and does not interpolate device or user input. If CIM is unavailable, the
command fails, or firmware returns blank/generic placeholder values, the scanner
leaves these fields unset rather than guessing. Non-Windows builds leave these
Windows-specific fields unset.
