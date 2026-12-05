# Staff identity and access control

This crate owns local staff identities, password verification, session issuance/revocation, and role policy.

## Security model

- Passwords are stored as Argon2id password hashes; plaintext passwords are never persisted.
- Session tokens are generated from cryptographically secure random bytes. Only SHA-256 token hashes are stored in PostgreSQL.
- Sessions expire after 12 hours and can be revoked.
- Staff accounts can be deactivated without deleting their audit identity.
- Failed logins increment a per-account counter and trigger a 15-minute lock after five failures.
- Email addresses are normalized to lowercase before lookup and protected by a case-insensitive unique index.
- Roles are administrator, inventory manager, technician, and viewer.
- The LAN is not treated as a trusted identity boundary.

## Bootstrap

The server may create the first administrator only when the staff table is empty and both `SAI_BOOTSTRAP_ADMIN_EMAIL` and `SAI_BOOTSTRAP_ADMIN_PASSWORD` are configured. The bootstrap password must be replaced through a controlled account-management workflow before production. Never commit these values or place them in public issue comments.

## Staff administration\n\nAdministrators can list accounts, create accounts, change roles, deactivate accounts, and inspect the immutable administration history. Each create, role change, and deactivation requires a reason and records the acting administrator, target account, before/after state, and timestamp in the same database transaction. An administrator cannot deactivate their own account.\n\n## Session handling

The API layer must accept session tokens only through the Authorization Bearer header, avoid logging them, and call `authenticate_session` for each protected request. Logout revokes the current session. The raw token is returned only at login and is never retrievable afterward.

## Authorization

- Administrator: all staff and inventory permissions.
- Inventory manager: read and manage inventory, but cannot administer staff accounts.
- Technician: read inventory and update condition/lifecycle records.
- Viewer: read-only inventory access.

This crate provides policy checks; HTTP handlers must enforce them on every command and query. Audit actor IDs must come from the authenticated session, never from request JSON.
