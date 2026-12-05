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

To remove the local agent:

```powershell
.\deploy\windows\Uninstall-SaiAgent.ps1
```

Uninstallation removes the local queue and token configuration. It does not revoke the server-side enrollment; revoke the agent separately in the staff dashboard.

The scheduled task checks for coordinated scan jobs every 15 minutes by default. A queued batch is pull-based rather than an immediate push; a computer claims its job on its next check-in. The agent retains queued observations locally when the server is unavailable. This is an initial deployment path, not a signed installer or managed auto-updater. Use HTTPS when server traffic crosses an untrusted network.
