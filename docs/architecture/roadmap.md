## Latest implementation checkpoint — 1 January 2027

- Re-verified the public repository through the connected GitHub integration. The default branch is `main`; the starting head was `1bd1f30735c184eb409bb02b4c730c49b4f1545f`. The repository is public, has 198 tracked files and 25 files under `docs/`, and has no open issues or pull requests. The connected GitHub integration has push permission.
- Enumerated all 25 documentation paths and reviewed the README, product capability register, architecture decisions, architecture and synchronization boundaries, module contract, OpenAPI contract, security threat model, audit workflows, scanner batches/history, mobile offline behaviour, Constellation, maintenance, notifications, reporting, scheduled archives, and backup/restore procedures. The product remains a single-authority, LAN-first Rust modular monolith with PostgreSQL canonical state, durable agent/PWA queues, and human-reviewed audit evidence. Cross-site replication remains intentionally deferred pending school approval.
- Inspected current-head check runs and combined statuses for `1bd1f307`: Socket Security passed, Vercel deployment passed, SonarQube Cloud analysis was cancelled, and no CircleCI check run or status was reported. A cancelled Sonar analysis is not a passing quality gate. No CircleCI execution is claimed.
- Added a fast-fail Bash syntax validation step to the CircleCI PostgreSQL integration job. It runs `bash -n` independently against the backup script, restore script, and PostgreSQL integration test before installing PostgreSQL clients or provisioning test databases. This catches syntax defects even when later integration setup is unavailable.
- Commits: `fced5a2d033831660d403a972732bbc2f203b590` (`ci: validate PostgreSQL recovery scripts before integration setup`) and `ecb590edcf495206c59c84a4c9096c3acb914c63` (`ci: make recovery syntax preflight fail-fast`). The preflight explicitly enables `set -euo pipefail`, parses each script separately, and prints one result line per file. The CircleCI job has not yet executed, so this is not runtime test evidence.
- Remaining blockers: no CircleCI execution is reported on the current head; the CircleCI project connection/trigger cannot be controlled through the available GitHub integration. SonarQube Cloud analysis must be rerun and its quality gate confirmed. PostgreSQL backup/restore integration, encrypted off-host replication, monitoring, and a measured restore rehearsal remain outstanding. The production Authenticode certificate, signed Windows distribution and real Windows migration/rollback rehearsal remain external/release gates. Permanent school-host, 100+ laptop LAN, accessibility/load, and staff-pilot acceptance evidence are still required.

## Latest implementation checkpoint — 31 December 2026

- Re-verified the public repository using the connected GitHub integration. The default branch is `main`; the starting head was `df55129c2c80e92199a6d6ee99563d23e459f9f1`. The repository is public, the connected account has push permission, and open issue and pull-request searches returned no results.
- Reviewed the README, all 25 paths under `docs/` (including the complete architecture decision set, engineering principles, product capability and Constellation specifications, API contract, security threat model, audit/duplicate/exception workflows, mobile operations, scanner batches/history, maintenance, reporting, synchronization, and recovery), the CircleCI configuration, and the backup/restore implementation and integration test. The current product remains a single-authority, LAN-first Rust modular monolith with PostgreSQL as canonical state, durable client queues, and human-reviewed audit evidence.
- The latest combined GitHub status for the starting head reports Vercel success only; no CircleCI status is reported. This does not satisfy the current-head CI acceptance gate. No CircleCI job execution is claimed.
- Extended `deploy/database/test-backup-restore.sh` with two path-normalization regression cases: a conventional leading `./` relative archive path must restore successfully, while an internal `..` component must be rejected before target database creation. Added cleanup for both synthetic target names so the test remains isolated and repeatable.
- Updated `docs/database-backup-recovery.md` to state the accepted relative-path form and rejected traversal form.
- Commits: `ed94cb20706d9e787a84d036eed6b97ca1aa6f14` (relative/traversal regression cases), `6002dd36ea3188cf282c4037b57ca004cdb2d974` (test database cleanup), and the recovery documentation update follows.
- These are committed regression cases, not passing PostgreSQL integration evidence. Shell syntax, the PostgreSQL suite, and CircleCI have not been executed in this run.
- Remaining blockers: connect/enable CircleCI and obtain a complete green current-head run; resolve the historical SonarCloud new-code duplication failure with actual duplicated-source locations; implement and verify encrypted off-host backup replication and monitoring; perform a measured restore rehearsal; provision the organization's Authenticode signing identity and validate signed Windows upgrades/rollback; and obtain the permanent school host, LAN fleet, and staff pilot approval.

## Latest implementation checkpoint — 30 December 2026

- Re-verified the public repository through the connected GitHub integration. The default branch is `main`; the starting head was `479ae53e1932acec5745da3813180a7402eaea6`, pushed on 28 December 2026. The repository has 317 recursive tree entries, 25 files under `docs/`, no open issues or pull requests, and the connected account has push permission.
- Re-read the README, architecture decisions, integrated-systems principles, architecture overview and synchronization design; enumerated all 25 documentation files and reviewed the recovery, audit, duplicate-investigation, mobile, maintenance, scanner, reporting, Constellation, security, module-contract and capability requirements. The authoritative architecture remains a single-authority, LAN-first Rust modular monolith with PostgreSQL as canonical state, durable agent/PWA queues, and human-reviewed audit evidence.
- The V1 current-head CircleCI gate remains open. GitHub's check-run/status endpoints did not return usable current-head CircleCI evidence in this run; the repository's README states CircleCI must be connected/enabled and that GitHub Actions is not used. A local checkout attempt failed because this execution environment could not resolve `github.com`. No shell or PostgreSQL test result is claimed.
- Found a restore-path hardening gap in `deploy/database/restore-sai-postgres.sh`: it rejected a symlink at the archive or manifest filename, but a regular file reached through a symlinked parent directory still passed the leaf-only check. This was inconsistent with the backup script's full-component path validation.
- The restore script now anchors relative paths to the physical working directory (while accepting the conventional leading `./` form), rejects explicit dot path components, and rejects symbolic links in every existing component of both archive and manifest paths before reading either input or creating a target database.
- Added a synthetic PostgreSQL integration regression that places a regular archive and manifest beneath a symlinked parent and asserts that restore rejects the path before creating the target database. Existing direct-file symlink, manifest, checksum, archive, and existing-target cases remain in the test.
- Updated `docs/database-backup-recovery.md` to describe the full-component restore check and its residual time-of-check/time-of-use limitation; restore inputs must remain in an operator-owned directory that untrusted users cannot modify.
- Implementation commits: `b6119a98f3d730b5c2132ee877ed3223e485189d` (restore path validation), `5c48efcb4c551f2d07048e2ec4b416c2a3dc2622` (regression coverage), and `125784a0fff52aed27a4400a8a4cbf90b108e546` (recovery documentation). The current checkpoint commit follows this documentation update.
- Remaining blockers: execute the full current-head CircleCI workflow and PostgreSQL recovery integration; resolve the outstanding SonarCloud duplication gate with actual duplicated-source locations; provision the organization's Authenticode certificate and signed release process; implement encrypted off-host backup replication and disk/failure monitoring; perform a measured restore rehearsal; complete production TLS/secrets/authentication controls; and obtain the permanent school host, LAN test fleet, and staff pilot approval.

## Latest implementation checkpoint — 28 December 2026

- Re-verified the live default branch through GitHub: `main` was at `0d4457c3baa84e43cec7a2fffb79986e4e74faa4` before this run. The repository is public, the connected GitHub identity has push permission, and the open issue and pull-request searches returned no results.
- Enumerated the recursive repository tree and confirmed 25 files under `docs/`. Reviewed the README, roadmap, architecture overview, threat model, PostgreSQL recovery specification, canonical Windows scanner instructions and updater, and the complete CircleCI configuration. The product remains a LAN-first Rust modular monolith with PostgreSQL authority, durable scanner/PWA queues, human-reviewed audit findings, and the functional staff Constellation.
- Inspected GitHub check runs for the starting head. SonarCloud Code Analysis failed its quality gate at 3.5% duplication on new code (maximum 3%); Socket Security succeeded. The combined commit status reported Vercel success. No CircleCI check/run was reported, so CircleCI execution remains unverified and must not be inferred from other checks.
- Found a CI security-gate defect in `.circleci/config.yml`: the RustSec command piped `cargo audit` into `tee` without enabling Bash `pipefail`. A non-zero audit exit could therefore be masked by a successful `tee`, allowing the dependency-audit job to pass despite findings or an audit execution failure.
- Changed the audit step to a multiline command beginning with `set -euo pipefail`, preserving the report artifact while ensuring the pipeline fails when `cargo audit` fails.
- Implementation commit: `13136d8cf93b4b85d074176a4b63ec53e4f99040`.
- The CI edit was committed through the GitHub contents API. The complete CircleCI pipeline, RustSec audit command, and other jobs have not been executed in this run. Re-run CircleCI on the new head and confirm the audit job fails when cargo-audit returns non-zero before marking this gate complete.
- Remaining blockers include the SonarCloud duplication failure, absence of a reported CircleCI run, unsigned engineering-only scanner artifacts, organization-controlled Authenticode identity, encrypted off-host backup and restore rehearsal, and approved school-host/LAN pilot evidence.

## Latest implementation checkpoint — 27 December 2026

- Re-inspected the live repository on `main` at `66f07797a17f72d640cdf0cf5d0e09e105b3d8c2`, repository metadata, README, CircleCI configuration, roadmap, architecture overview, module contract, threat model, OpenAPI contract, scanner instructions, backup/recovery specification, Constellation regression test, recent commits, and open issue/PR searches. The repository is public, `main` is the default branch, and the open issue and pull-request searches returned no results.
- The current head's GitHub combined status reports Vercel success only. GitHub Actions workflow lookup returned no runs for the commit; this repository uses CircleCI, so that endpoint is not evidence about CircleCI.
- Found two concrete defects in the Windows artifact build step in `.circleci/config.yml`: the checksum sidecar was written before `artifact_sha256` was assigned, so it contained an empty digest; and the file contained duplicated, malformed shell/YAML text after the `full-validation` workflow declaration. The previous config also had a checksum-format string with an escaped newline that did not produce the intended portable sidecar.
- Replaced the malformed CircleCI configuration with a clean single workflow containing the seven existing required jobs. In the Windows build step, the executable digest is now computed before writing the sidecar; the sidecar references the published artifact filename; the manifest uses the same filename and digest; and explicit assertions verify the manifest, sidecar, source commit, and built executable checksum.
- The CircleCI pipeline remains the sole CI provider. No GitHub Actions workflow was added. The fix does not sign the scanner; the artifact remains unsigned and engineering-only.
- Implementation commit: `bb0a14c575670d60f6e579e7de65e6126a76432e`.
- The change was committed through GitHub's contents API. CircleCI execution, YAML schema validation, Windows cross-compilation, and the other six jobs have not yet been observed on this new head. Do not mark V1 or V3 exit gates complete until CircleCI reports all seven required jobs successful and the real Windows acceptance checks are completed.

## Latest implementation checkpoint — 26 December 2026

- Re-inspected the live public repository on `main` at `d77638524b91b51369ac838e294f793c3bdf9a20`, enumerated all 25 files under `docs/`, and reviewed the README, architecture decisions and principles, product capability register, synchronization, security, audit, mobile, reporting, maintenance, scan-batch/history, scheduled-reporting, recovery, scanner, CircleCI, and relevant implementation files. The repository has no open issues or pull requests.
- The current combined GitHub status reports Vercel success only; no CircleCI status is reported for this head. Historical CI evidence does not satisfy the current-head validation gate.
- Found a Windows artifact integrity usability defect in the existing CircleCI job: the checksum sidecar contained the runner-local build path, and the manifest named `sai-scanner.exe`, while CircleCI publishes the executable as `sai-scanner-unsigned.exe`. A downloaded artifact therefore could not be verified using its published sidecar as-is, and the manifest artifact name did not match the published filename.
- Updated the Windows build step to write a checksum sidecar referencing the published filename, record that same filename in the manifest, and assert that the sidecar digest and manifest digest/name agree before storing artifacts. Updated the canonical scanner instructions with the exact post-download verification command.
- This fixes artifact naming and checksum portability only. The artifact remains unsigned and engineering-only; Authenticode signing, trusted release provenance, real Windows installation/update/rollback tests, and managed rollout remain outstanding.
- No CircleCI execution or Windows build was available during this run. Do not treat the committed pipeline change as a passing build.

## Latest implementation checkpoint — 23 December 2026

- Re-inspected the live default branch and full recursive tree. The actual starting head was `7e1e5132285fe86a427420be97f35d28088476f7`; earlier conversational checkpoint hashes were not used as evidence.
- Enumerated all 25 files under `docs/` and reviewed the architecture, decisions, integrated-systems principles, roadmap, synchronization, product capabilities, Device Constellation, security, scanner, audit, mobile, reporting, and database recovery requirements.
- Found a remaining backup-path traversal issue: the backup script rejected a symlink only when the final configured directory itself was a symlink. A symlink in an existing parent component could still redirect `mkdir -p`, `chmod`, and backup writes.
- The backup script now walks every path component before destination creation and rejects any existing symlink component. Explicit `.` and `..` components are rejected to keep the checked path unambiguous. Relative paths are anchored to the physical current working directory.
- Added a synthetic regression test for a symlinked parent directory and verified in the test source that the real target directory's mode is unchanged and the nested destination remains absent.
- Updated `docs/database-backup-recovery.md` to describe the full path-component restriction.
- Implementation commits: `eca7acd` (backup path validation), `3218451` (nested-symlink regression), and `b5356bb` (recovery documentation).
- This run did not execute Bash or PostgreSQL integration tests. A complete current-head CircleCI result remains required; no test is marked passed based only on source inspection.

## Latest implementation checkpoint — 22 December 2026

- Re-inspected the live `main` head (`ea71b60`), README, recovery scripts and integration test, CircleCI configuration, endpoint-agent documentation, recent commits, and open issue/PR searches.
- Found a missing backup-script prerequisite: `backup-sai-postgres.sh` uses `cut` to extract the SHA-256 digest but did not include `cut` in its command preflight. The restore script already preflights it.
- Added `cut` to the backup preflight so missing checksum tooling fails before destination creation, permission changes, locking, or database access.
- Added a regression case that runs the backup script with a deliberately restricted `PATH` lacking `cut` and asserts the destination directory is not created.
- Updated `docs/database-backup-recovery.md` to list the exact backup and restore preflight dependencies.
- Commits: `0bac6a1` (backup preflight), `f0c253a` (regression test), and `80e7f04` (recovery documentation).
- The new regression and PostgreSQL suite have not been executed in this environment. A current-head CircleCI result is still required; do not treat this change as a passing integration test.

## Latest implementation checkpoint — 21 December 2026

- Re-inspected the live default branch (`main`, starting head `b08b41ad4b13129810c154e9f2df2a02131ded30`), recursive repository tree, README, all 25 files under `docs/`, backup/restore scripts, PostgreSQL integration test, CircleCI pipeline, recent commits, open issues, open pull requests, and current combined commit status.
- The configured backup destination was passed directly to `mkdir -p` and `chmod 700` without rejecting a symlink. A manipulated `SAI_BACKUP_DIR` could cause the script to change permissions on and write backups into an unintended directory.
- The backup script now rejects a symlink at the configured destination path before directory creation, permission changes, lock acquisition, or database access; it also verifies the resulting path is a directory.
- The PostgreSQL integration test creates a synthetic symlink destination and verifies rejection without changing the real target directory mode or writing files there.
- Follow-up hardening strips trailing path separators before the symlink check, closing the `symlink/` path-form bypass; the integration test checks both the plain and trailing-slash forms. Implementation commits: `c674a8a`, `c033745`, and `ed01cbd`; regression test commit: `a1365fc`.
- Updated `docs/database-backup-recovery.md` with the destination-path restriction.
- Shell syntax and PostgreSQL execution are not claimed in this run; the regression is included in the existing CircleCI backup/restore integration step and awaits a current-head run.

## Latest implementation checkpoint — 20 December 2026

- Re-inspected the live default branch and current implementation. The current branch head at the start of this run was `20b35032f372b75cb47b73b5233e261aeaefbb7b`; this differs from older checkpoint references elsewhere in this document, which are historical and must not be treated as current branch state.
- The restore script invokes `cut` to extract the SHA-256 digest from `sha256sum` output, but its required-command preflight did not check for `cut`. Added `cut` to the preflight list so a missing dependency fails immediately with the same explicit diagnostic as other required utilities.
- Updated `docs/database-backup-recovery.md` to distinguish backup and restore utility prerequisites.
- Implementation commit: `c3de8d3`; documentation commit: `528f1bb`.
- GitHub reported Vercel success on the starting head. The current head after these commits has not yet been validated by CircleCI; no shell syntax or PostgreSQL integration result is claimed from this run.

## Latest implementation checkpoint — 19 December 2026

- Fixed the backup/restore integration test's database-existence assertions. The prior test passed psql variables to SQL supplied with `-c`; psql does not interpolate variables in that execution mode, so those assertions could fail before checking the intended database state. The test now validates generated database identifiers and uses safe SQL literals through a shared helper.
- The checksum-tampering case now explicitly asserts that no target database was created. The existing-target case now asserts the database remains present and queryable after restore rejection.
- Implementation commits: `2dcda1b` and `3292b77`. The existing-target case now seeds a sentinel row and verifies it remains unchanged after rejection. These are test-harness corrections; PostgreSQL-backed execution remains pending and no passing result is claimed.
- The latest default-branch head before this change was `f0768d1`, which adds the integrated-systems engineering principles. Those principles are policy guidance, not a new milestone: use the smallest justified design, preserve module boundaries, and measure before adding runtime complexity.
- On `f0768d1`, GitHub reported Socket Security success and Vercel deployment success. SonarCloud failed the new-code duplication gate at 3.5% (required ≤3%). No CircleCI result was reported for that head.


- Restore manifest SHA-256 validation now accepts valid hexadecimal digests regardless of letter case by normalizing the parsed value before comparison.
- The PostgreSQL backup/restore integration test includes a successful restore using an uppercase checksum manifest and verifies the restored synthetic row count.
- This is a code and regression-test change; PostgreSQL integration execution and current-head CircleCI evidence remain pending.

# Implementation roadmap

**Status:** Implementation checkpoint — 17 December 2026. Core product workflows are represented in the repository. The active phase remains evidence-driven validation, deployment hardening, and controlled school acceptance. A checked box means implementation is present; it does not mean the relevant CI job or real-world acceptance test has passed.

**Current validation state (verified against GitHub on 17 December 2026):** The branch head at the start of this run was `d9595e6`. This run committed restore regression coverage and fail-before-create assertions in `fa64791` and `cb13ff0`, recovery documentation in `80da339`, CircleCI policy wording in `07b177c`, the first checkpoint update in `f50b4b3`, README status correction in `557d0c2`, and the README status clarification in `903011d`. GitHub reports no combined statuses or check runs on `4316dc9`; the final README-only commit has not yet reported checks. the prior checkpoint `f50b4b3` had Socket Security success and Vercel pending. No CircleCI run or later SonarCloud analysis is established. The last recorded SonarCloud failure remains the 3.5% new-code duplication result on `319e064`; it is historical and not a current-head result. The earlier full CircleCI run on `f925a8b` is historical evidence only.

The PostgreSQL backup/restore integration test now verifies that malformed/unsupported/duplicate-checksum manifests and symlinked archive or manifest inputs are rejected before any target database is created. The test also checks that each rejected input leaves no target database behind. These tests are committed but have not been executed: this run could not obtain a local checkout because outbound DNS resolution for github.com failed, and no disposable PostgreSQL service was available. Do not treat source inspection as shell-syntax or integration-test evidence.

**Commit discipline:** Commit complete, reviewable milestones—not individual edits. Group implementation, tests, and documentation for one coherent change. Avoid commit-per-step behaviour.

## M0 — Architecture foundation

- [x] Confirm Rust-first, microkernel-inspired modular monolith direction.
- [x] Define local-first and offline behaviour.
- [x] Define initial module boundaries and data ownership.
- [x] Define security principles and threat areas.
- [x] Establish repository safety rules.
- [ ] Review and approve open architecture decisions.

**Exit gate:** Core design decisions are recorded, unresolved decisions are visible, and module contracts are stable enough to prototype.

## M1 — Core kernel and workspace

- [x] Establish the Rust workspace and shared contracts/kernel crate boundaries.
- [x] Implement environment-backed server configuration with validation and a loopback-only default.
- [x] Implement module manifests, capability-policy validation, dependency ordering, lifecycle, and health reporting.
- [x] Implement a versioned event envelope and bounded in-process event notification bus.
- [x] Add structured tracing, liveness/readiness endpoints, and module-status endpoint.
- [x] Establish CircleCI formatting, workspace test, and Clippy jobs.
- [x] Add basic Prometheus metrics for process uptime and module readiness.
- [ ] Verify the executable service and all workspace checks in CircleCI.

**Exit gate:** A minimal service starts reproducibly, registers built-in modules, exposes health, and passes automated tests. The exit gate remains open until CircleCI evidence is reviewed.

## M2 — Identity, access, and inventory

- [x] Implement local staff identities, Argon2id password hashing, first-admin bootstrap, 12-hour hashed bearer sessions, revocation, account deactivation, and per-account failed-login lockout.
- [x] Define administrator, inventory manager, technician, and viewer roles; enforce role checks on inventory API commands.
- [x] Add administrator-only staff list/create/role-change/deactivation/history endpoints with immutable reason-bearing audit events.
- [ ] Add password changes/recovery and account invitation/reset workflows.
- [x] Establish PostgreSQL asset records, unique institutional asset codes, condition/lifecycle types, validation, lookup, and paginated search.
- [x] Record asset creation, condition changes, and lifecycle changes in the same transaction as the asset mutation; history captures actor, reason, before/after state, and timestamp and is append-only at the database layer.
- [x] Implement explicit active/in-repair/retired lifecycle transitions, with retired assets terminal in the ordinary workflow.
- [x] Attribute asset API mutations to the authenticated staff identity; denied-action security event logging remains to be added.
- [x] Add an authenticated Constellation read-model endpoint grouping canonical assets and latest scanner candidates by department/location, with condition/lifecycle and freshness states.
- [x] Build the initial staff dashboard and interactive visual Constellation with searchable map/list views, asset detail/history, reason-bearing condition/lifecycle updates, unmatched discovery candidates, and linked-device freshness.

**Exit gate:** Authorized staff can create, update, search, and review assets; unauthorized actions are rejected and audited. The Constellation groups registered and discovered devices, distinguishes online/stale/missing states, and opens canonical asset details or candidate observation history.

## M3 — Windows discovery agent

**Consolidation issue:** `agents/windows-scanner` is the selected canonical implementation because it provides DPAPI token protection, HTTPS enforcement, durable scan-run history, and the stronger SQLite outbox. `crates/agent` and `deploy/windows/` are legacy and must not be used for new installations. The old updater/rollback workflow and any existing legacy queue migration still require an explicit replacement or retirement decision before deleting the old agent.


- [x] Define an initial allowlist of collected hardware attributes (hostname, OS, CPU model, memory, and disk capacity).
- [x] Implement agent enrollment and revocation APIs with hashed per-agent credentials.
- [x] Implement authenticated scan-run creation, batch observation ingestion, idempotency, and completion APIs.
- [x] Add the first Rust scanner executable with a durable SQLite observation queue and LAN submission.
- [x] Add Windows-specific CIM/SMBIOS enrichment for manufacturer and device model, leaving unavailable or generic values unset.
- [x] Add a Windows scheduled-task installer with a SYSTEM task principal, machine-scoped DPAPI token protection, and restrictive configuration/queue ACLs.
- [x] Add an uninstall script that removes the scheduled task, executable, and local DPAPI credential; local outbox purge is explicit.
- [x] Add an administrator-initiated Windows updater that pins an independently configured Authenticode publisher thumbprint, rejects invalid signatures and non-forward versions, verifies the staged executable, and rolls back failed replacement.
- [ ] Establish the production code-signing certificate, signed release pipeline/manifest, and managed fleet rollout.
- [ ] Add Windows service installation and health-verified managed upgrades.
- [x] Add durable bounded exponential retry/backoff with jitter for queued observations, preserving retry timing across process restarts.
- [x] Retain rejected observations and expose local pending/rejected counts and rejection reasons through the scanner `--status` command.
- [x] Add scan-run history with live polling of running statuses and accepted/duplicate/rejected observation counts.
- [x] Add durable multi-agent scan batches with expected agent counts, expiring job leases, retry limits, partial-failure rollups, and agent-level job state.
- [x] Publish scan-batch creation, per-agent job lease, completion, and failure events in the same transactions as batch/job state changes.
- [x] Expose the latest persisted agent observations as provisional Device Constellation nodes.
- [x] Poll active scan-run state and accepted observation counts into a live Device Constellation banner.
- [x] Refresh Constellation observations every five seconds during active scanner runs and once after the final run completes, without a full page reload.

**Exit gate:** A disconnected agent safely queues observations and submits them with exactly-once effect despite at-least-once delivery. A running batch scan visibly updates the Constellation and exposes partial failures.

## M4 — QR and mobile field operations

- [x] Generate 256-bit opaque QR tokens, store only token hashes, and support reason-bearing issue/reissue/revocation with immutable events.
- [x] Render printable physical asset labels in the staff dashboard.
- [x] Resolve QR scans through a URL fragment and authenticated POST body so the bearer token is not sent in the URL or access logs.
- [x] Publish an installable PWA manifest, app icon, service-worker shell cache, and fragment-based QR resolution compatible with the phone camera.
- [x] Add an in-app camera QR scanner with authenticated token resolution and manual-entry fallback.
- [x] Add a durable IndexedDB offline mobile edit queue for condition, lifecycle, and location changes, with ordered synchronization and optimistic-concurrency conflict preservation.
- [x] Support controlled mobile edits, condition reports, and location updates with required reasons and role checks.
- [x] Record QR issuance and revocation actors, reasons, and timestamps.
- [x] Refresh canonical asset and Constellation state after authorized condition/location changes.

**Exit gate:** An authorized staff member can scan a label on a phone, view the correct asset, and submit an auditable update that is reflected in the visual map.

## M5 — Audit intelligence

- [x] Define an initial live audit scope across canonical assets, scanner observations, and explicit agent-to-asset links.
- [x] Compare scan observations with canonical assets through one-to-one, reason-bearing reconciliation links.
- [x] Compute explainable live findings for new/unmatched devices, repeated hostnames, never-observed agents, stale/missing linked devices, and staff-reported damaged assets.
- [x] Keep absence as a freshness signal rather than proof of loss; stale begins at 24 hours and missing at seven days.
- [x] Expose new, stale, missing, and damaged states in the Constellation and audit review page.
- [x] Add finding acknowledgement/resolution with append-only review history.
- [x] Define durable duplicate-investigation decision and event-history persistence (migration 0012).
- [x] Expose authenticated duplicate-investigation decision and history APIs; add reason-bearing dashboard outcome controls.
- [x] Build side-by-side candidate evidence comparison and expose investigation event history in the dashboard.
- [x] Add expiring, reason-bearing finding exceptions, manager-only creation/revocation, and append-only exception history.
- [x] Persist immutable audit run snapshots and expose authenticated create/list/retrieve APIs.
- [x] Add dashboard access to saved runs, snapshot evidence, finding review state, reason-bearing transitions, and append-only review history.
- [x] Flag shared hardware profiles across distinct scanner agents as low-severity human-review candidates; never auto-merge or label devices as duplicates from specifications alone.
- [x] Detect changed hardware profiles between the two latest observations, compare only fields known in both, and assign an explainable heuristic confidence/severity.

**Exit gate:** A test dataset containing new, missing, changed, duplicate, and unmatched devices produces correct, explainable findings and corresponding visual states.

## M6 — Synchronization and remote access

- [x] Record the single-authority LAN topology, client queue boundaries, delivery semantics, trust boundaries, and future remote-replication constraints in [the synchronization architecture](synchronization.md).
- [x] Implement server-enforced idempotency receipts for PWA mutation IDs, atomically committed with condition, lifecycle, and location changes.
- [x] Implement transactional domain-event outbox across inventory, discovery, staff identity, audit workflows, notifications, and reporting write paths.
- [x] Add immutable consumer inbox receipts, payload-hash deduplication, per-aggregate checkpoints, and a multi-instance-safe local archive consumer.
- [x] Expose authenticated synchronization backlog status for inventory managers and administrators.
- [x] Expose oldest pending event age and a 60-second stalled-consumer warning in the API and reporting dashboard.
- [x] Detect missing/inconsistent aggregate event versions and orphaned event streams; surface integrity warnings without automatically skipping events.
- [x] Add manager-authorized stream-metadata recovery guarded by contiguous immutable event history, expected-version concurrency checks, and an actor-attributed recovery event.
- [x] Emit staff bootstrap, creation, role-change, and deactivation events without credentials or session secrets.
- [x] Emit audit-run, finding-workflow, duplicate-investigation, and exception events in the originating transaction.
- [x] Emit report-schedule creation/pause/resume and scheduled-archive events in the originating transaction.
- [x] Emit notification read-receipt, report-export, and scheduled-archive access events transactionally.
- [x] Define optimistic-concurrency conflict policy; preserve conflicts for human review and prohibit automatic last-write-wins or device-driven canonical asset changes.
- Add authenticated remote access or optional remote sync endpoint only after a school-approved network and identity deployment decision.
- Test internet outages, reconnects, duplicate delivery, and partial failures.
- [x] Add PostgreSQL integration coverage for outbox rollback, concurrent aggregate version allocation, and competing consumers sharing durable inbox/checkpoints; wire it into CircleCI (execution evidence remains pending).
- [x] Keep the Constellation query-backed from canonical assets, accepted observations, and agent links; refresh it after PWA queue acknowledgements and during active scan runs.

**Exit gate:** LAN workflows remain available during internet loss and queued changes synchronize without silent data loss.

## M7 — Reports and operational intelligence

- [x] Add a print-ready inventory and audit management report that staff can save as PDF from the browser, including recent scanner activity and accepted/duplicate/rejected counts.
- [x] Add a controlled-field CSV export for the asset register.
- [x] Add CSV export for current audit findings with stable identifiers, severity, evidence fields, and timestamps.
- [x] Record immutable export audit events before asset CSV, audit CSV, and management PDF generation; restrict export-history access to inventory managers and administrators.
- [x] Add immutable maintenance and repair records with work type, description, performer/vendor, date, optional cost, authenticated APIs, and asset-detail history.
- [x] Add a persistent staff inbox for high/medium audit findings, per-user read receipts, related asset/agent links, and role-controlled acknowledgement/resolution through append-only finding history.
- [x] Add daily lifecycle-transition and latest-per-day audit-finding trend views to management reporting.
- [x] Add persistent interval-based scheduled report generation, immutable JSON archives, per-retrieval access history, and audited archive downloads.
- [x] Add operational overview summaries with direct links to audit evidence, staff notifications, network scan history, and management reports.

**Exit gate:** Management can generate reproducible reports whose figures can be traced to source records and audit scopes.

## M8 — Hardening and school pilot

**Deployment boundary:** The production server must run independently on a permanent school-controlled host. The developer's laptop may be used for development or temporary demonstrations only; it must not be a production dependency.


- Perform LAN load and reliability tests.
- [x] Add checksum-verified PostgreSQL custom-format backups, retention, overlap protection, daily systemd scheduling, and non-destructive restore into a new database.
- [x] Add synthetic PostgreSQL backup/restore integration coverage for successful restore, checksum rejection, and existing-target protection; CircleCI execution evidence is pending.
- [ ] Perform and record a restore rehearsal; test upgrade/rollback.
- Review authentication, authorization, secrets, and agent update security.
- Validate usability with school staff.
- Document deployment, operations, and incident procedures.
- Run a controlled pilot before broad rollout.
- Performance-test the Constellation with 120+ assets and larger synthetic datasets; verify keyboard navigation, contrast, and reduced-motion support.

**Exit gate:** A documented pilot passes security, reliability, recovery, accessibility, visual consistency, and user-acceptance checks.

## Cross-cutting quality gates

Every milestone must include:

- Unit tests for domain rules.
- Integration tests for persistence and module boundaries.
- Negative tests for invalid or unauthorized requests.
- Structured diagnostics without leaking secrets or personal data.
- Migration and rollback considerations where persistence changes.
- Documentation updated alongside behaviour.
- Evidence from tests; no feature is marked complete solely because code compiles.


---

## Current execution plan — validation checkpoint

The repository has enough implemented surface area to begin validation now. Run the existing CircleCI pipeline, use failures to identify concrete defects, and fix them in grouped milestones.

### V1 — Run and stabilize CircleCI

- [x] Confirm CircleCI is connected to the repository and builds `main`.
- [x] Trigger and review a complete five-job `full-validation` workflow on commit `f925a8b`; all five jobs passed and Vercel passed.
- [ ] Run the complete workflow again after the current scanner deployment-scheduling changes.
- [x] Refactor Constellation grouping into focused helpers and add synthetic 120-device regression coverage; the new CircleCI test step is committed, with execution evidence pending.
- [x] Recheck the 14 December SonarCloud run: Socket passed; SonarCloud failed the new-code duplication threshold (3.5% versus 3%). No reliability failure was reported in that check-run summary.
- [x] Correct the backup-test libpq service-file heredoc and make the RustSec JSON artifact upload run after an audit failure; the corrected workflow still requires a CircleCI execution.
- [x] Keep GitHub Actions out of the delivery path; CircleCI remains the CI system of record.

**Exit gate:** The current repository head has one complete green CircleCI run, with no skipped required job. This does not replace real Windows or school-LAN acceptance testing.

### V2 — Inspect and demonstrate the current UI

- [ ] Open the latest Vercel deployment and review its build result and runtime behaviour.
- [ ] Resolve the currently reported production build failure before treating the hosted UI as demonstrable.
- [ ] Review dashboard, Device Constellation, asset detail/history, scan batches, audit review, QR/mobile, notifications, synchronization status, and reporting flows.
- [ ] Capture desktop and mobile visual reviews; record broken routes, empty states, interaction defects, and accessibility issues.
- [ ] Verify the Constellation against realistic 120+ device data and ensure list/search alternatives remain usable.

**Exit gate:** The production build succeeds and primary staff workflows can be demonstrated without mock-only UI state.

### V3 — Consolidate the Windows scanner (current)

- [x] Compare the two implementations and select `agents/windows-scanner` as canonical.
- [x] Port batch-job claiming/completion, retry/backoff, queue status, and hardware enrichment parity.
- [x] Restore independent six-hour scan, 15-minute job check-in, and 60-second in-process queue-sync cadences.
- [ ] Validate the installer and bulk-deployment scripts' 15-minute batch check-in plus six-hour standalone scan tasks in the next CI run and on a real Windows host.
- [x] Replace the legacy updater path with the canonical signed `Update-SaiScanner.ps1` workflow; explicitly retire the old updater for new installations and upgrades.
- [x] Document and test legacy `crates/agent` SQLite outbox migration, including the old installer paths, read-only source validation, transactional import of pending/rejected rows and retry metadata, duplicate-import protection, and source retention. Actual Windows task migration rehearsal remains pending.
- [ ] Remove duplicate build/deployment paths only after replacement coverage and migration decisions are complete.
- [x] Build and publish an unsigned Windows release-mode scanner executable plus SHA-256 digest from CircleCI; document the artifact as test-only and not approved for production distribution.
- [ ] Align signed release artifacts, install/update/uninstall scripts, and operator instructions.

**Exit gate:** One documented scanner artifact is built by CI and is the only supported new Windows deployment path; existing legacy installations have a safe migration/retirement procedure.

### V4 — Production server and security readiness

- [ ] Provide reproducible installation and service management on the permanent school host.
- [ ] Configure PostgreSQL access restrictions, TLS/reverse proxy, production secrets, migrations, restart policy, logs, and health monitoring.
- [ ] Add password change/recovery and invitation/reset workflows.
- [ ] Add network-level login rate limiting and denied-action security logging.
- [ ] Define credential rotation, data retention, and incident response procedures.

**Exit gate:** The server can be installed, restarted, upgraded, monitored, and administered without the developer's laptop.

### V5 — Reliability, recovery, and release engineering

- [ ] Test scanner offline queue recovery, duplicate delivery, retry, partial batch failure, server restart, and database outage/reconnect.
- [ ] Test simultaneous edits and verify conflicts remain visible for human resolution.
- [ ] Complete signed scanner release artifacts and trusted release-manifest verification.
- [ ] Add fleet rollout reporting and health-verified upgrade/rollback.
- [ ] Add encrypted off-host backups, failure/disk monitoring, and a documented restore rehearsal with measured RPO/RTO.
- [x] Validate restore manifest format, checksum syntax/uniqueness, and reject symlink inputs before archive restore; PostgreSQL integration execution remains pending.

**Exit gate:** Failure scenarios recover without silent data loss, and release/backup procedures are repeatable.

### V6 — School acceptance and pilot

- [ ] Validate with 100+ real school laptops over the school LAN.
- [ ] Test QR labels and mobile edits on real phones.
- [ ] Validate staff roles, audit evidence, report totals, and PDF output.
- [ ] Test Constellation performance, keyboard access, contrast, reduced motion, and mobile usability.
- [ ] Obtain school staff acceptance and document operational ownership before broad rollout.

**Exit gate:** A controlled pilot passes operational, security, recovery, usability, and management acceptance.

### Known boundaries for the first single-school release

- The local archive synchronization consumer records durable receipts and checkpoints; it is not a second writable asset database or remote replication service.
- Remote replication/multi-site failover remains deferred until a school-approved network and identity architecture exists.
- A missing scan observation is a freshness signal, not proof of theft or permanent loss.
- CI success is necessary but does not prove Windows installation, real LAN discovery, school workflow acceptance, or production recovery.
