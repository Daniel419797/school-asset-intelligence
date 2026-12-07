# Legacy Windows agent deployment (retired)

These scripts target the superseded `sai-agent.exe` implementation in `crates/agent`. Do not use them for new installations or upgrades. The supported scanner is now `sai-scanner.exe` from `agents/windows-scanner`.

Use the canonical deployment documentation and scripts:

- Build: `cargo build --manifest-path agents/Cargo.toml --release -p sai-windows-scanner`
- Install: `agents/windows-scanner/scripts/Install-SaiScanner.ps1`
- Bulk LAN deployment: `agents/windows-scanner/scripts/Deploy-SaiScanner.ps1`
- Uninstall: `agents/windows-scanner/scripts/Uninstall-SaiScanner.ps1`

The canonical installer creates a 15-minute batch check-in task and a separate six-hour standalone scan task. It protects the agent credential with machine-scoped DPAPI and applies restrictive ACLs to the local outbox and configuration.

The old installer/updater/uninstaller files are retained only as a reference for existing legacy installations. They are unsupported and must not be used for new installations, upgrades, or against a canonical scanner installation. The maintained signed-update and rollback implementation is `agents/windows-scanner/scripts/Update-SaiScanner.ps1`; it requires a valid Authenticode signature from an explicitly supplied, independently approved publisher thumbprint.

## Legacy outbox migration

The canonical installer and bulk deploy script recognize the legacy outbox locations created by the retired installer:

- `%ProgramData%\SchoolAssetIntelligence\Agent\agent-state.db`
- `%ProgramData%\SchoolAssetIntelligence\agent.db`

They invoke `sai-scanner.exe import-legacy` before unregistering the legacy scheduled task. The importer opens the old SQLite database read-only, validates the legacy `observation_queue` schema and each serialized observation/idempotency key, and transactionally imports pending and rejected observations plus retry metadata into the canonical queue. A migration receipt prevents importing the same source twice. The source database is retained; the installer does not delete it or silently discard rows. A failed import aborts migration and leaves the legacy queue available for investigation and retry.

The importer has unit coverage for pending/rejected preservation, retry metadata, malformed keys, and duplicate-import refusal. Actual task migration and rollback still require a Windows-host rehearsal before school rollout.
