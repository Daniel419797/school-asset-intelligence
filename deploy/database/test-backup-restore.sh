#!/usr/bin/env bash
# Integration test for the PostgreSQL backup/restore scripts.
# Uses only a disposable PostgreSQL database and synthetic records.
set -Eeuo pipefail

: "${PGSERVICEFILE:?Set PGSERVICEFILE to a test-only libpq service file}"
: "${PGPASSFILE:?Set PGPASSFILE to a test-only password file}"
: "${SAI_TEST_SOURCE_SERVICE:?Set SAI_TEST_SOURCE_SERVICE}"
: "${SAI_TEST_RESTORE_SERVICE:?Set SAI_TEST_RESTORE_SERVICE}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
WORK_DIR="$(mktemp -d)"
RESTORE_DB="sai_restore_test_$$_${RANDOM}"
SOURCE_DB="${SAI_TEST_SOURCE_DATABASE:-sai_backup_test}"
EXISTING_DB="${RESTORE_DB}_existing"
UPPERCASE_DB="${RESTORE_DB}_uppercase"
BACKUP_FILE=""
cleanup() {
  if [[ -n "$BACKUP_FILE" ]]; then
    rm -f "$BACKUP_FILE" "${BACKUP_FILE%.dump}.manifest"
  fi
  dropdb --maintenance-db="service=$SAI_TEST_RESTORE_SERVICE" --if-exists "$RESTORE_DB" >/dev/null 2>&1 || true
  dropdb --maintenance-db="service=$SAI_TEST_RESTORE_SERVICE" --if-exists "$EXISTING_DB" >/dev/null 2>&1 || true
  dropdb --maintenance-db="service=$SAI_TEST_RESTORE_SERVICE" --if-exists "$UPPERCASE_DB" >/dev/null 2>&1 || true
  dropdb --maintenance-db="service=$SAI_TEST_RESTORE_SERVICE" --if-exists "$SOURCE_DB" >/dev/null 2>&1 || true
  rm -rf "$WORK_DIR"
}
trap cleanup EXIT

for command in psql createdb dropdb sha256sum; do
  command -v "$command" >/dev/null 2>&1 || { echo "Missing required command: $command" >&2; exit 2; }
done

export PGSERVICEFILE PGPASSFILE
psql "service=$SAI_TEST_SOURCE_SERVICE" -X -v ON_ERROR_STOP=1 <<'SQL'
CREATE TABLE IF NOT EXISTS inventory_assets (
  id integer PRIMARY KEY,
  asset_code text NOT NULL UNIQUE
);
TRUNCATE inventory_assets;
INSERT INTO inventory_assets (id, asset_code)
VALUES (1, 'SAI-SYNTHETIC-001'), (2, 'SAI-SYNTHETIC-002');
SQL

SAI_BACKUP_DIR="$WORK_DIR/backups" \
  PGSERVICE="$SAI_TEST_SOURCE_SERVICE" \
  PGSERVICEFILE="$PGSERVICEFILE" \
  bash "$ROOT/deploy/database/backup-sai-postgres.sh"

BACKUP_FILE="$(find "$WORK_DIR/backups" -maxdepth 1 -type f -name 'sai-postgres-*.dump' -print -quit)"
[[ -n "$BACKUP_FILE" ]] || { echo "Backup script did not publish a dump." >&2; exit 1; }
[[ -s "${BACKUP_FILE%.dump}.manifest" ]] || { echo "Backup manifest is missing." >&2; exit 1; }

# Malformed or unsupported manifests must fail before any database is created.
ORIGINAL_MANIFEST="${BACKUP_FILE%.dump}.manifest"
cp "$ORIGINAL_MANIFEST" "$WORK_DIR/original.manifest"
for invalid_case in format checksum duplicate-checksum; do
  cp "$WORK_DIR/original.manifest" "$ORIGINAL_MANIFEST"
  case "$invalid_case" in
    format)
      sed -i 's/^format=postgres-custom$/format=unknown/' "$ORIGINAL_MANIFEST"
      ;;
    checksum)
      sed -i 's/^sha256=.*/sha256=not-a-checksum/' "$ORIGINAL_MANIFEST"
      ;;
    duplicate-checksum)
      printf 'sha256=%064d\n' 0 >> "$ORIGINAL_MANIFEST"
      ;;
  esac
  invalid_target="${RESTORE_DB}_invalid_${invalid_case//-/_}"
  if SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
    SAI_RESTORE_DATABASE="$invalid_target" \
    PGSERVICEFILE="$PGSERVICEFILE" PGPASSFILE="$PGPASSFILE" \
    bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$BACKUP_FILE"; then
    echo "Restore unexpectedly accepted an invalid $invalid_case manifest." >&2
    exit 1
  fi
  exists="$(psql "service=$SAI_TEST_RESTORE_SERVICE dbname=postgres" -X -A -t -v ON_ERROR_STOP=1 \
    -v "target=$invalid_target" -c "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = :'target')")"
  [[ "$exists" == "f" ]] || { echo "Invalid $invalid_case manifest created a database." >&2; exit 1; }
done
cp "$WORK_DIR/original.manifest" "$ORIGINAL_MANIFEST"

# Restore must reject symbolic links for either input before creating a database.
for linked_input in archive manifest; do
  linked_backup="$WORK_DIR/symlink-$linked_input.dump"
  linked_manifest="${linked_backup%.dump}.manifest"
  rm -f "$linked_backup" "$linked_manifest"
  if [[ "$linked_input" == "archive" ]]; then
    ln -s "$BACKUP_FILE" "$linked_backup"
    cp "$WORK_DIR/original.manifest" "$linked_manifest"
  else
    cp "$BACKUP_FILE" "$linked_backup"
    ln -s "$WORK_DIR/original.manifest" "$linked_manifest"
  fi
  linked_target="${RESTORE_DB}_symlink_$linked_input"
  if SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
    SAI_RESTORE_DATABASE="$linked_target" \
    PGSERVICEFILE="$PGSERVICEFILE" PGPASSFILE="$PGPASSFILE" \
    bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$linked_backup"; then
    echo "Restore unexpectedly accepted a symlink $linked_input." >&2
    exit 1
  fi
  exists="$(psql "service=$SAI_TEST_RESTORE_SERVICE dbname=postgres" -X -A -t -v ON_ERROR_STOP=1 \
    -v "target=$linked_target" -c "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = :'target')")"
  [[ "$exists" == "f" ]] || { echo "Symlink $linked_input created a database." >&2; exit 1; }
done

SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
  SAI_RESTORE_DATABASE="$RESTORE_DB" \
  PGSERVICEFILE="$PGSERVICEFILE" \
  PGPASSFILE="$PGPASSFILE" \
  bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$BACKUP_FILE"

restored_count="$(psql "service=$SAI_TEST_RESTORE_SERVICE dbname=$RESTORE_DB" -X -A -t -v ON_ERROR_STOP=1 -c 'SELECT COUNT(*) FROM inventory_assets')"
[[ "$restored_count" == "2" ]] || { echo "Expected two restored synthetic assets, got $restored_count." >&2; exit 1; }

# SHA-256 hexadecimal is case-insensitive; uppercase manifest digests remain valid.
uppercase_checksum="$(sed -n 's/^sha256=//p' "$WORK_DIR/original.manifest" | tr '[:lower:]' '[:upper:]')"
sed "s/^sha256=.*/sha256=$uppercase_checksum/" "$WORK_DIR/original.manifest" > "$ORIGINAL_MANIFEST"
SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
  SAI_RESTORE_DATABASE="$UPPERCASE_DB" \
  PGSERVICEFILE="$PGSERVICEFILE" \
  PGPASSFILE="$PGPASSFILE" \
  bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$BACKUP_FILE"
uppercase_count="$(psql "service=$SAI_TEST_RESTORE_SERVICE dbname=$UPPERCASE_DB" -X -A -t -v ON_ERROR_STOP=1 -c 'SELECT COUNT(*) FROM inventory_assets')"
[[ "$uppercase_count" == "2" ]] || { echo "Uppercase checksum restore did not preserve synthetic assets." >&2; exit 1; }
cp "$WORK_DIR/original.manifest" "$ORIGINAL_MANIFEST"

# A modified archive must be rejected before a target database is created.
TAMPERED_FILE="$WORK_DIR/tampered.dump"
cp "$BACKUP_FILE" "$TAMPERED_FILE"
printf 'tamper' >> "$TAMPERED_FILE"
cp "${BACKUP_FILE%.dump}.manifest" "${TAMPERED_FILE%.dump}.manifest"
if SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
  SAI_RESTORE_DATABASE="${RESTORE_DB}_tampered" \
  PGSERVICEFILE="$PGSERVICEFILE" PGPASSFILE="$PGPASSFILE" \
  bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$TAMPERED_FILE"; then
  echo "Restore unexpectedly accepted a checksum-mismatched archive." >&2
  exit 1
fi

# Existing databases are never overwritten.
createdb --maintenance-db="service=$SAI_TEST_RESTORE_SERVICE" "$EXISTING_DB"
if SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
  SAI_RESTORE_DATABASE="$EXISTING_DB" \
  PGSERVICEFILE="$PGSERVICEFILE" PGPASSFILE="$PGPASSFILE" \
  bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$BACKUP_FILE"; then
  echo "Restore unexpectedly accepted an existing target database." >&2
  exit 1
fi

echo "Backup/restore integration checks passed (synthetic assets only)."
