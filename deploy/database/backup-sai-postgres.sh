#!/usr/bin/env bash
set -Eeuo pipefail
umask 077

: "${PGSERVICE:?Set PGSERVICE to a libpq service alias}"
: "${PGSERVICEFILE:?Set PGSERVICEFILE to the protected libpq service file}"

BACKUP_DIR="${SAI_BACKUP_DIR:-/var/backups/school-asset-intelligence}"
RETENTION_DAYS="${SAI_BACKUP_RETENTION_DAYS:-30}"
SERVICE_ALIAS="$PGSERVICE"

if ! [[ "$RETENTION_DAYS" =~ ^[0-9]+$ ]] || (( RETENTION_DAYS < 1 )); then
  echo "SAI_BACKUP_RETENTION_DAYS must be a positive integer." >&2
  exit 2
fi

for command in pg_dump pg_restore psql sha256sum cut flock find; do
  command -v "$command" >/dev/null 2>&1 || { echo "Missing required command: $command" >&2; exit 2; }
done

while [[ "$BACKUP_DIR" != "/" && "$BACKUP_DIR" == */ ]]; do
  BACKUP_DIR="${BACKUP_DIR%/}"
done

# Check every existing path component, not only the leaf. A symlink in a
# parent directory would otherwise redirect mkdir/chmod and backup writes.
if [[ "$BACKUP_DIR" != /* ]]; then
  BACKUP_DIR="$(pwd -P)/$BACKUP_DIR"
fi
backup_path_prefix=""
IFS='/' read -r -a backup_path_parts <<< "$BACKUP_DIR"
for backup_path_part in "${backup_path_parts[@]}"; do
  [[ -z "$backup_path_part" ]] && continue
  if [[ "$backup_path_part" == "." || "$backup_path_part" == ".." ]]; then
    echo "SAI_BACKUP_DIR must not contain dot path components." >&2
    exit 2
  fi
  backup_path_prefix+="/$backup_path_part"
  if [[ -L "$backup_path_prefix" ]]; then
    echo "SAI_BACKUP_DIR must not contain symbolic-link path components." >&2
    exit 2
  fi
done

mkdir -p "$BACKUP_DIR"
if [[ ! -d "$BACKUP_DIR" ]]; then
  echo "SAI_BACKUP_DIR must resolve to a directory." >&2
  exit 2
fi
chmod 700 "$BACKUP_DIR"
exec 9>"$BACKUP_DIR/.backup.lock"
if ! flock -n 9; then
  echo "Another SAI backup is already running." >&2
  exit 1
fi

timestamp="$(date -u +%Y%m%dT%H%M%S%NZ)"
base="sai-postgres-$timestamp"
temporary_dump="$BACKUP_DIR/.$base.dump.tmp"
temporary_manifest="$BACKUP_DIR/.$base.manifest.tmp"
dump_file="$BACKUP_DIR/$base.dump"
manifest_file="$BACKUP_DIR/$base.manifest"
cleanup() {
  rm -f "$temporary_dump" "$temporary_manifest"
}
trap cleanup EXIT

connection="service=$SERVICE_ALIAS"
database_name="$(psql "$connection" -X -A -t -v ON_ERROR_STOP=1 -c 'SELECT current_database()')"
if [[ -z "$database_name" ]]; then
  echo "Could not resolve the database name from PGSERVICE." >&2
  exit 1
fi

echo "Creating PostgreSQL custom-format backup of $database_name..."
pg_dump --dbname="$connection" --format=custom --compress=9 --no-owner --no-acl --file="$temporary_dump"

echo "Verifying archive readability..."
pg_restore --list "$temporary_dump" >/dev/null

checksum="$(sha256sum "$temporary_dump" | cut -d' ' -f1)"
dump_version="$(pg_dump --version)"
mv "$temporary_dump" "$dump_file"
{
  printf 'created_at_utc=%s\n' "$timestamp"
  printf 'database_name=%s\n' "$database_name"
  printf 'service_alias=%s\n' "$SERVICE_ALIAS"
  printf 'pg_dump_version=%s\n' "$dump_version"
  printf 'sha256=%s\n' "$checksum"
  printf 'format=postgres-custom\n'
} > "$temporary_manifest"
chmod 600 "$dump_file" "$temporary_manifest"
mv "$temporary_manifest" "$manifest_file"

echo "Backup created: $dump_file"
echo "Manifest: $manifest_file"

find "$BACKUP_DIR" -maxdepth 1 -type f -name 'sai-postgres-*.dump' -mtime "+$RETENTION_DAYS" -print -delete
find "$BACKUP_DIR" -maxdepth 1 -type f -name 'sai-postgres-*.manifest' -mtime "+$RETENTION_DAYS" -print -delete
