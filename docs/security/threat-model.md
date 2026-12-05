# Initial threat model

**Status:** Initial assessment updated for staff identity, inventory, scanner deployment, and controlled agent replacement. Production deployment controls remain incomplete.

## 1. Assets to protect

- Inventory records and asset history.
- Device observations and hardware identifiers.
- Staff accounts, roles, and authentication sessions.
- Agent enrollment credentials and update signing material.
- QR identifiers and the actions they authorize.
- Audit findings, reports, and backups.
- Database integrity and availability.
- Remote synchronization credentials and queued changes.

## 2. Trust boundaries

- Windows scanner agent to school-hosted API.
- Staff browser/PWA to API.
- Module to module interfaces.
- School LAN to remote environment.
- Application service to database.
- Build and release pipeline to deployed scanner binaries.
- Administrators and ordinary staff.

A school LAN is not automatically a trusted security boundary. Devices may be misconfigured, shared, compromised, or connected by unauthorized users.

## 3. Threats and mitigations

| Threat | Initial mitigation |
|---|---|
| Unauthorized staff access | Implemented local staff accounts, Argon2id password hashing, expiring/revocable hashed bearer sessions, account deactivation, failed-login lockout, and role checks on inventory commands; TLS, administrative audit events, and recovery controls remain outstanding |
| Forged scanner submissions | Per-agent credentials, enrollment, revocation, payload validation |
| Stolen agent credential | Rotation, revocation, least privilege, secure storage |
| Duplicate or replayed submissions | Idempotency keys, event IDs, timestamps, replay-aware processing |
| Malicious or malformed payload | Strict schemas, size limits, validation, safe parsing |
| QR guessing or tampering | Random opaque identifiers; QR possession alone does not grant edit permission |
| Unauthorized asset edits | Authorization checks and immutable audit trail |
| Database exposure | Bind database to trusted interfaces, strong credentials, firewall rules, encrypted backups |
| Internet outage | LAN-first workflows and durable queues |
| Data loss during retry | Durable queue, acknowledgement only after persistence, retry and recovery tests |
| Compromised scanner update | Administrator-initiated updater requires a valid Authenticode signature, exact preconfigured publisher thumbprint, forward-only version, staged re-verification, and rollback; signed release pipeline and automated fleet rollout remain outstanding |
| Sensitive data leakage in logs | Structured log allowlist, redaction, no credentials or full device identifiers |
| Public repository disclosure | Synthetic examples only; secret scanning; no real school exports |
| Remote endpoint compromise | Narrow sync scope, strong service identity, least privilege, revocation |

## 4. Data minimization

The scanner must collect only attributes necessary for inventory and support. The allowlist must be reviewed before implementation.

Do not collect:
- User documents or file contents.
- Browser history or browsing activity.
- Keystrokes, screenshots, or screen recordings.
- Personal account credentials.
- User activity surveillance data.
- Network traffic contents.

Potential inventory attributes such as serial number, hardware UUID, MAC address, OS version, CPU, memory, storage, and device model require an explicit necessity and retention review. Not every field should automatically be collected.

## 5. QR security

A QR label identifies an asset; it is not an authentication factor.

- Use random, non-sequential opaque identifiers.
- Do not encode serial numbers, MAC addresses, staff names, or other sensitive values.
- Require an authenticated and authorized session for edits.
- Rate-limit resolution endpoints.
- Provide a process to revoke and replace compromised or damaged labels.
- Avoid exposing sensitive asset information on unauthenticated lookup pages.

## 6. Agent security

- Agent enrollment must be deliberate and attributable.
- Credentials must be unique per agent or installation.
- Revocation must take effect promptly.
- The agent should run with the least privileges required for approved hardware discovery.
- Collection scope must be explicit and visible.
- Updates must be authenticated and integrity-checked.
- The agent must not execute arbitrary commands received from the server.
- The controlled Windows updater accepts a locally staged binary, pins the expected Authenticode signer thumbprint supplied independently by an administrator, rejects invalid signatures and non-forward versions, and retains the previous executable for rollback.
- Never obtain the trusted signer thumbprint from the candidate binary or the same untrusted channel that supplied it.
- The repository does not include a code-signing certificate, signed production executable, release manifest, or automatic update downloader. The updater has not yet been exercised on Windows.

## 7. Operational controls

Before a school pilot:

- Define administrator and staff roles.
- Define password/session policy and account recovery.
- Define agent credential rotation and revocation.
- Restrict database network exposure.
- Configure encrypted backups and test restoration.
- Define data retention and deletion policy with the school.
- Document incident response and lost-device procedures.
- Test access control and audit logging.
- Review remote access configuration.
- Provision and independently verify the code-signing publisher certificate and thumbprint before distributing signed updates.
- Test agent upgrade, failed-upgrade rollback, and scheduled-task recovery on supported Windows versions.

## 8. Implemented controls and remaining gaps

The current implementation includes Argon2id password hashes, random bearer tokens with only SHA-256 hashes stored, 12-hour expiry, session revocation, immediate account-deactivation enforcement, per-account lockout after five failed attempts, and role-checked inventory endpoints. Asset mutation history records the authenticated staff ID and a required reason.

The Windows deployment includes machine-scope DPAPI protection for the enrollment token, restrictive filesystem ACLs, a SYSTEM scheduled task, and an administrator-initiated updater with Authenticode publisher pinning and executable rollback. These controls do not constitute a signed release pipeline or managed fleet rollout.

The development server still lacks TLS termination, IP/network-level login rate limiting, password reset/recovery, administrator action history, and production secret-management integration. Do not expose it to untrusted networks until those controls and deployment review are complete.

## 9. Open security questions

- Which identity provider or local authentication method will the school use?
- Who is authorized to enroll or revoke scanner agents?
- Which hardware attributes are necessary and approved?
- What retention period applies to raw observations and audit logs?
- Who may view full serial numbers and other device identifiers?
- Will remote access use a school-approved VPN, identity-aware gateway, or another controlled method?
- Who owns backups and incident response after deployment?
- Which organization-controlled code-signing certificate and publisher thumbprint will be trusted for agent releases?
