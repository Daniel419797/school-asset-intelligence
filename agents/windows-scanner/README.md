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
- `SAI_AGENT_TOKEN` — optional development override. Never put it in source control or command-line arguments.
- `SAI_AGENT_TOKEN_FILE` — optional path to the DPAPI-protected token file; defaults to `%ProgramData%\SchoolAssetIntelligence\agent-token.dpapi`.
- `SAI_ALLOW_INSECURE_LAN=true` — optional development-only override for plain HTTP on a trusted isolated test LAN.
- `SAI_AGENT_QUEUE_PATH` — optional SQLite outbox path. On Windows the default is under `%ProgramData%\SchoolAssetIntelligence\queue.sqlite`.

The agent refuses plain HTTP to non-loopback hosts by default. For an isolated test LAN only, an administrator can explicitly set `SAI_ALLOW_INSECURE_LAN=true`; this exposes bearer credentials to network interception and must not be used for production or untrusted networks. Configure HTTPS and secure secret storage before broad rollout. The `provision` command stores the token using machine-scoped Windows DPAPI. The installer restricts the token and SQLite outbox directory to SYSTEM and local Administrators. Use the environment-variable override only for development.

## Commands

- `sai-scanner provision` — securely prompt for the one-time token and protect it with Windows DPAPI.
- `sai-scanner provision-stdin` — accept a one-time token through standard input for non-interactive, encrypted PowerShell Remoting deployment; the token is not accepted as a command-line argument.
- `sai-scanner scan` — collect one standalone local observation, persist it, then attempt synchronization.
- `sai-scanner check-in` — poll for a batch job; collect only when a job is claimed, and synchronize any queued observations.
- `sai-scanner sync` — deliver all queued observations.
- `sai-scanner run` — scan and synchronize every six hours while the process remains running.

A failed network request does not discard queued observations. Scan-run UUIDs and observation idempotency UUIDs are persisted before network transmission. Retried requests therefore do not create duplicate observations.

## Collected fields

Hostname, operating-system name/version, CPU model, total physical memory, and total storage capacity. On Windows, manufacturer and model are collected from the read-only `Win32_ComputerSystem` CIM provider when firmware values are usable. Generic placeholders and unavailable values remain unset; non-Windows builds leave these fields unset. Serial numbers, MAC addresses, hardware UUIDs, user accounts, documents, browser data, screenshots, keystrokes, and network traffic are not collected.

The agent reports observations as untrusted discovery evidence. It never creates or changes canonical inventory assets.

## LAN installation

1. Build the Windows executable and place it on an internal HTTPS download endpoint or a read-only school network share.
2. Enroll the target laptop in the administrator Agent Fleet page and copy the one-time token.
3. Run an elevated PowerShell session on the laptop and execute:

   ```powershell
   .\scripts\Install-SaiScanner.ps1 -PackageSource \\school-server\packages\sai-scanner.exe -ServerUrl https://inventory.school.local -ExpectedSignerThumbprint YOUR_40_HEX_CERTIFICATE_THUMBPRINT
   ```

4. Paste the one-time token when the hidden prompt appears. The installer creates two Windows Scheduled Tasks: a 15-minute batch check-in and a six-hour standalone inventory scan. Both use a small runtime wrapper. The wrapper reads non-secret server/queue settings from the ACL-protected ProgramData configuration file, so the scheduled process does not depend on stale service environment variables.

The installer and bulk deployment script are for fresh installations only; they refuse to overwrite an existing canonical installation. Use the signed updater for upgrades so the existing scanner is stopped, verified, and recoverable. Both installation paths require a valid Authenticode signature from the independently approved publisher thumbprint; the unsigned CircleCI engineering artifact cannot be installed. For a temporary isolated test LAN without TLS, pass `-AllowInsecureLan`. This permits bearer tokens to traverse the network in clear text and is not suitable for production. When upgrading from the retired `sai-agent`, the installer stops its scheduled task, imports an existing `Agent\agent-state.db` or `agent.db` outbox, and only then unregisters the old task. The legacy database is retained for rollback and manual verification. The installer does not require a USB drive; the executable can be read from a school LAN share. A managed remote deployment mechanism (Group Policy or authenticated PowerShell Remoting) is still needed to install on many laptops without visiting each machine.

### Signed scanner updates

Use `scripts\\Update-SaiScanner.ps1` from an elevated PowerShell session with a release executable signed by the approved SAI code-signing certificate:

```powershell
.\\scripts\\Update-SaiScanner.ps1 -CandidateExecutable .\\releases\\sai-scanner.exe -ExpectedSignerThumbprint YOUR_40_HEX_CERTIFICATE_THUMBPRINT
```

The scanner exposes its Cargo package version through `sai-scanner version`; bump the package version for each release. The publisher thumbprint is an explicit deployment input; do not use a thumbprint copied from an untrusted release or commit it as an assumed production identity. The updater rejects invalid signatures, unapproved publishers, unparseable or non-forward versions, and staged/installed SHA-256 mismatches. It stops both scheduled tasks and confirms that neither task nor scanner process remains running before replacing the executable. It retains the existing executable as a rollback copy, verifies the replacement, runs an offline local-queue health check, and restarts the tasks. If either task does not stop within the configured timeout, replacement is aborted. On failure it restores the previous executable and attempts to restart the previous scanner. The updater does not modify the SQLite queue, DPAPI token, or scanner configuration. A signed release and actual Windows execution are still required before production rollout.

To remove the scanner, run `scripts\\Uninstall-SaiScanner.ps1` from an elevated PowerShell session. It removes the scheduled task, executable, and local DPAPI credential. The local outbox is preserved unless `-PurgeLocalData` is explicitly supplied. Revoke the agent in the server administrator console as a separate step.


## Bulk deployment over the school LAN

The Agent Fleet page supports atomic enrollment of up to 100 devices and downloads a one-time credential CSV. Its ComputerName column is populated from the agent name, so use the Windows computer name when enrolling each device.

Prerequisites:
- PowerShell Remoting / WinRM enabled on each target laptop.
- The deployment account has local administrator rights on those laptops.
- The deployment workstation can reach each laptop over the school LAN.
- The scanner executable is built for Windows and available on the deployment workstation.

Run from an elevated PowerShell session:

~~~powershell
.\scripts\Deploy-SaiScanner.ps1 -CredentialsCsv .\sai-agent-enrollment.csv -PackagePath .\target\release\sai-scanner.exe -ServerUrl https://inventory.school.local -ExpectedSignerThumbprint YOUR_40_HEX_CERTIFICATE_THUMBPRINT
~~~

For an isolated test LAN without TLS, add -AllowInsecureLan. This sends bearer tokens over clear-text HTTP and is not suitable for production. Add -RemoveCredentialCsv to remove the local one-time credential CSV after every device succeeds. Failed devices are reported individually so the CSV can be retained securely for retries.

The deployment script copies the executable through authenticated PowerShell Remoting and verifies the transferred copy's Authenticode signature and pinned publisher thumbprint again on the target laptop before installing it. It provisions each token through standard input, stores it with machine-scoped DPAPI, applies restrictive local ACLs, and registers a 15-minute SYSTEM batch check-in task and a separate six-hour SYSTEM inventory task; both launch the same configuration wrapper. Both tasks are configured to start and continue while the laptop is on battery power, and missed runs start when the device becomes available. No USB drive is required.

## CI Windows build artifact

The CircleCI `windows-scanner-check` job cross-compiles the canonical scanner for `x86_64-pc-windows-gnu` in release mode and stores:

- `scanner/sai-scanner-unsigned.exe`
- `scanner/sai-scanner-unsigned.exe.sha256` — checksum sidecar whose filename entry is `sai-scanner-unsigned.exe`, so it can be verified after downloading both files into the same directory with `sha256sum --check sai-scanner-unsigned.exe.sha256`.
- `scanner/sai-scanner-unsigned.exe.manifest` — versioned build metadata containing the package version, target triple, source commit, executable SHA-256, and `artifact=sai-scanner-unsigned.exe`, matching the published artifact name. The pipeline checks that the sidecar and manifest identify the same digest and downloadable filename.

The manifest is descriptive build provenance, not a digital signature or a trust anchor. Verify the executable digest against the manifest before controlled evaluation. Production distribution still requires an organization-controlled Authenticode certificate, an independently provisioned publisher thumbprint, and a signed release process. Never treat the unsigned manifest as authorization to install or update a production scanner.

These are unsigned engineering/test artifacts. They prove the Windows target can be linked and provide a reproducible CI-produced binary for controlled evaluation; they are **not approved production releases**. Do not distribute them broadly or use the signed updater with them. Production rollout remains blocked on an organization-controlled code-signing certificate, a signed release process, publisher-thumbprint pinning, and real Windows installation/update/rollback tests.
