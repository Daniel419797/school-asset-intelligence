# Windows agent deployment

Build the scanner from the repository root:

```powershell
cargo build --release --manifest-path crates/Cargo.toml -p sai-agent
```

From an elevated PowerShell session, install it as a scheduled task:

```powershell
.\deploy\windows\Install-SaiAgent.ps1 -ServerUrl "http://192.168.1.10:8080" -AgentToken "<unique-agent-enrollment-token>" -AgentExecutable ".\target\release\sai-agent.exe" -IntervalMinutes 15
```

The installer creates a ProgramData installation directory, stores the enrollment token encrypted with machine-scope DPAPI and protects the configuration and SQLite queue with Windows ACLs (SYSTEM and local Administrators only), creates a local SQLite state database, registers a SYSTEM scheduled task, and starts the first scan. Use one token per computer.

## Updating an installed agent

The updater accepts a locally staged executable only. It does not download or execute update instructions supplied by the server. Updates are rejected unless the candidate has a valid Windows Authenticode signature from the exact publisher thumbprint supplied by the administrator, and its product/file version is strictly greater than the installed version.

Obtain the expected signer thumbprint from an independently verified deployment record. Do not copy it from the candidate file or an untrusted download page. The publisher certificate must be trusted by Windows and suitable for code signing. No signing certificate or signed release binary is included in this repository.

From an elevated PowerShell session:

```powershell
.\deploy\windows\Update-SaiAgent.ps1 -CandidateExecutable "C:\Staging\sai-agent.exe" -ExpectedSignerThumbprint "<40-hex-character-approved-thumbprint>"
```

The updater verifies the signature before and after staging, stops the scheduled task, replaces only the executable, verifies the installed signature/version, and restarts the task. It preserves the DPAPI-protected configuration and SQLite observation queue. If replacement or verification fails, it restores the previous executable and attempts to restart it. A rollback copy is retained after a successful update; manage these copies under the school's software-change and disk-retention policy.

This is a controlled, administrator-initiated update mechanism, not a fleet-wide managed rollout. It does not fetch manifests, download packages, rotate agent credentials, or prove that the new process completed a healthy scan. Do not use it until the publisher certificate and thumbprint have been provisioned through a trusted channel. The script has not yet been executed on a Windows test host.

## Uninstalling

```powershell
.\deploy\windows\Uninstall-SaiAgent.ps1
```

Uninstallation removes the local queue and token configuration. It does not revoke the server-side enrollment; revoke the agent separately in the staff dashboard.

The scheduled task checks for coordinated scan jobs every 15 minutes by default. A queued batch is pull-based rather than an immediate push; a computer claims its job on its next check-in. The agent retains queued observations locally when the server is unavailable. Use HTTPS when server traffic crosses an untrusted network.
