# PostgreSQL backup and recovery

## Backup format and safety

`deploy/database/backup-sai-postgres.sh` creates a PostgreSQL custom-format dump. It:

- Uses a libpq service alias rather than embedding credentials in command arguments.
- Acquires a non-blocking filesystem lock to prevent overlapping local backups.
- Writes to a temporary file, verifies readability with `pg_restore --list`, then publishes the dump.
- Writes a SHA-256 checksum and a non-secret manifest containing the database name, UTC creation time, service alias, and client version.
- Restricts backup directory and file permissions and applies configurable retention (30 days by default).

The backup script preflights `pg_dump`, `pg_restore`, `psql`, `sha256sum`, `cut`, `flock`, and `find` before creating or changing the destination directory. The restore script preflights `pg_restore`, `psql`, `createdb`, `dropdb`, `sha256sum`, `sed`, and `cut` before validating the archive. It rejects `SAI_BACKUP_DIR` when the configured directory or any existing parent path component is a symbolic link, and rejects explicit `.` or `..` path components, before changing permissions or writing backup files. The restore script likewise rejects symbolic links in every existing component of both the archive and manifest paths, not only a symlink at the final filename; it normalizes a leading `./` and anchors relative paths to the physical working directory before checking. These checks reduce path-redirection risk but do not eliminate time-of-check/time-of-use races; keep restore inputs in an operator-owned directory that untrusted users cannot modify. The restore script preflights `pg_restore`, `psql`, `createdb`, `dropdb`, `sha256sum`, `sed`, and `cut` before validating the archive.

## Connection configuration

Create a protected libpq service file, for example `/etc/sai/pg_service.conf`:

```ini
[sai-backup]
host=127.0.0.1
port=5432
dbname=school_asset_intelligence
user=sai_backup
sslmode=prefer
```

Create `/etc/sai/pgpass` with the matching host, port, database, user, and password entry. Restrict it to the service account:

```sh
sudo chown sai-backup:sai-backup /etc/sai/pgpass
sudo chmod 600 /etc/sai/pgpass
sudo chown root:sai-backup /etc/sai/pg_service.conf
sudo chmod 640 /etc/sai/pg_service.conf
```

Use a database role with the privileges required by PostgreSQL `pg_dump` to read all application tables and sequences. Keep credentials out of source control and shell command arguments.

## Daily systemd schedule (Ubuntu)

Create the backup account and protected destination:

```sh
sudo useradd --system --home /nonexistent --shell /usr/sbin/nologin sai-backup
sudo install -d -o sai-backup -g sai-backup -m 0700 /var/backups/school-asset-intelligence
sudo install -d -o root -g sai-backup -m 0750 /etc/sai
```

Install the connection files as described above. Place the repository at `/opt/school-asset-intelligence` (or update the service's `ExecStart` path), then install and enable the timer:

```sh
sudo install -m 0644 deploy/database/sai-backup.service /etc/systemd/system/
sudo install -m 0644 deploy/database/sai-backup.timer /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now sai-backup.timer
systemctl list-timers sai-backup.timer
```

The timer runs daily at 02:00 UTC with up to 15 minutes of randomized delay and catches up after downtime. The service runs as the restricted `sai-backup` account, with a private temporary directory and write access only to the backup destination.

Run a backup manually before relying on the timer:

```sh
sudo systemctl start sai-backup.service
sudo journalctl -u sai-backup.service --no-pager -n 100
```

For a manual run, configure `PGSERVICE=sai-backup` and `PGSERVICEFILE=/etc/sai/pg_service.conf`, then run the script with Bash. Override `SAI_BACKUP_DIR` or `SAI_BACKUP_RETENTION_DAYS` only when required.

## Restore procedure

Restore is deliberately non-destructive. It requires regular non-symlink dump and manifest files, validates the manifest format (`postgres-custom`) and exactly one 64-character hexadecimal SHA-256 value before reading the archive, normalizes the hexadecimal digest to lowercase (SHA-256 text is case-insensitive), and verifies the checksum and archive readability, refuses to overwrite an existing database, creates a new database, and restores inside one transaction. Unsupported formats, malformed or duplicate checksum entries, symlink inputs, and checksum mismatches are rejected before target database creation. If restoration fails, it removes the fresh target database created by the script. It then verifies that `public.inventory_assets` exists and reports the restored asset count.

Configure a separate privileged libpq service alias that can create databases. The script connects to the maintenance database `postgres` using this alias:

```ini
[sai-restore-admin]
host=127.0.0.1
port=5432
dbname=postgres
user=sai_restore_admin
sslmode=prefer
```

Create a separate `/etc/sai/pgpass-restore` entry for the restore service and restrict it to the operator account with mode `0600`. Then restore to a new database name:

```sh
export PGSERVICEFILE=/etc/sai/pg_service.conf
export PGPASSFILE=/etc/sai/pgpass-restore
export SAI_RESTORE_SERVICE=sai-restore-admin
export SAI_RESTORE_DATABASE=school_asset_intelligence_restore_20261205
bash deploy/database/restore-sai-postgres.sh /var/backups/school-asset-intelligence/sai-postgres-TIMESTAMP.dump
```

The target name must be a new, simple PostgreSQL identifier. The source database is never modified. After verification, point a staging application instance at the restored database and run its health, authentication, inventory, scanner, audit, and report checks before any production cutover.

## Recovery boundaries and operational requirements

- The database dump excludes object ownership and ACLs (`--no-owner --no-acl`). Restore objects are owned by the restore role. Provision required roles, grants, extensions, and tablespace configuration separately.
- This is a database backup, not a backup of server binaries, environment files, TLS certificates, Windows agent binaries, or staff browser IndexedDB queues.
- Backups contain sensitive inventory and staff data. Store the backup directory on an encrypted volume, restrict off-host copies, and use encrypted transport. The script itself does not encrypt dump files.
- A local disk backup does not protect against host or disk loss. Copy verified backups to a separate protected host or object store using an independently secured process.
- The 30-day retention policy is local and age-based. Monitor free disk space and backup timer/service failures.
- Define the production recovery-point objective and recovery-time objective with the school. When the daily timer succeeds, the nominal backup interval is 24 hours; failures or extended outages increase the actual recovery-point gap. This is not continuous replication.
- Perform and record a restore rehearsal at least monthly and after major schema or PostgreSQL upgrades. A backup is not considered recoverable until a restore has been tested.

No backup or restore command has been run against the user's database as part of this repository change.

## Automated safety checks

`deploy/database/test-backup-restore.sh` runs against a disposable PostgreSQL database with synthetic asset rows. It verifies that a custom-format backup can be restored into a new database, that restored inventory rows are present, that unsupported formats, malformed and duplicate checksum entries, uppercase hexadecimal checksums, checksum-mismatched archives, and symlinked archive/manifest inputs and internal dot-dot path components are rejected before target database creation; conventional leading `./` relative paths are accepted after normalization; the test also verifies invalid inputs leave no target database behind and that an existing target database is never overwritten. CircleCI runs this script in the PostgreSQL integration job. These checks exercise the scripts and PostgreSQL client behaviour; they do not replace an off-host backup replication test or a restore rehearsal using a representative, school-approved staging backup.
