# Legacy Windows agent deployment (retired)

These scripts target the superseded `sai-agent.exe` implementation in `crates/agent`. Do not use them for new installations or upgrades. The supported scanner is now `sai-scanner.exe` from `agents/windows-scanner`.

Use the canonical deployment documentation and scripts:

- Build: `cargo build --manifest-path agents/Cargo.toml --release -p sai-windows-scanner`
- Install: `agents/windows-scanner/scripts/Install-SaiScanner.ps1`
- Bulk LAN deployment: `agents/windows-scanner/scripts/Deploy-SaiScanner.ps1`
- Uninstall: `agents/windows-scanner/scripts/Uninstall-SaiScanner.ps1`

The canonical installer creates a 15-minute batch check-in task and a separate six-hour standalone scan task. It protects the agent credential with machine-scoped DPAPI and applies restrictive ACLs to the local outbox and configuration.

The old installer/updater/uninstaller files remain in this directory temporarily while their signed-update and rollback behaviour is assessed for migration. They are not compatible with the canonical scanner's executable, state database, or scheduled-task layout. Do not run them against a canonical installation. Existing installations of the retired `sai-agent.exe` must be migrated deliberately; do not point the new scanner at the old SQLite database or delete the old queue without a verified migration plan.
