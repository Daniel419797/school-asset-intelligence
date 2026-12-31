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
  dropdb --maintenance-db="service=$SAI_TEST_RESTORE_SERVICE" --if-exists "${RESTORE_DB}_relative" >/dev/null 2>&1 || true
  dropdb --maintenance-db="service=$SAI_TEST_RESTORE_SERVICE" --if-exists "${RESTORE_DB}_dotdot" >/dev/null 2>&1 || true
  dropdb --maintenance-db="service=$SAI_TEST_RESTORE_SERVICE" --if-exists "$SOURCE_DB" >/dev/null 2>&1 || true
  rm -rf "$WORK_DIR"
}
trap cleanup EXIT

for command in psql createdb dropdb sha256sum stat; do
  command -v "$command" >/dev/null 2>&1 || { echo "Missing required command: $command" >&2; exit 2; }
done

export PGSERVICEFILE PGPASSFILE

# Reject a symlink destination before chmod or any backup write can follow it.
REAL_BACKUP_DIR="$WORK_DIR/real-backup-directory"
LINKED_BACKUP_DIR="$WORK_DIR/linked-backup-directory"
mkdir -p "$REAL_BACKUP_DIR"
chmod 755 "$REAL_BACKUP_DIR"
ln -s "$REAL_BACKUP_DIR" "$LINKED_BACKUP_DIR"
if SAI_BACKUP_DIR="$LINKED_BACKUP_DIR" \
  PGSERVICE="$SAI_TEST_SOURCE_SERVICE" \
  PGSERVICEFILE="$PGSERVICEFILE" \
  bash "$ROOT/deploy/database/backup-sai-postgres.sh"; then
  echo "Backup unexpectedly accepted a symlink destination." >&2
  exit 1
fi
directory_mode="$(stat -c '%a' "$REAL_BACKUP_DIR")"
[[ "$directory_mode" == "755" ]] || {
  echo "Rejected symlink destination changed target directory permissions." >&2
  exit 1
}
[[ -z "$(find "$REAL_BACKUP_DIR" -mindepth 1 -maxdepth 1 -print -quit)" ]] || {
  echo "Rejected symlink destination wrote files into its target." >&2
  exit 1
}
if SAI_BACKUP_DIR="$LINKED_BACKUP_DIR/" \
  PGSERVICE="$SAI_TEST_SOURCE_SERVICE" \
  PGSERVICEFILE="$PGSERVICEFILE" \
  bash "$ROOT/deploy/database/backup-sai-postgres.sh"; then
  echo "Backup unexpectedly accepted a trailing-slash symlink destination." >&2
  exit 1
fi
directory_mode="$(stat -c '%a' "$REAL_BACKUP_DIR")"
[[ "$directory_mode" == "755" ]] || {
  echo "Trailing-slash symlink rejection changed target directory permissions." >&2
  exit 1
}
[[ -z "$(find "$REAL_BACKUP_DIR" -mindepth 1 -maxdepth 1 -print -quit)" ]] || {
  echo "Trailing-slash symlink rejection wrote files into its target." >&2
  exit 1
}

# Reject a symlink in an existing parent component, not just a symlink
# at the final destination. The nested destination must never be created.
REAL_PARENT="$WORK_DIR/real-parent"
LINKED_PARENT="$WORK_DIR/linked-parent"
NESTED_BACKUP_DIR="$LINKED_PARENT/nested-backups"
mkdir -p "$REAL_PARENT"
chmod 755 "$REAL_PARENT"
ln -s "$REAL_PARENT" "$LINKED_PARENT"
if SAI_BACKUP_DIR="$NESTED_BACKUP_DIR" \
  PGSERVICE="$SAI_TEST_SOURCE_SERVICE" \
  PGSERVICEFILE="$PGSERVICEFILE" \
  bash "$ROOT/deploy/database/backup-sai-postgres.sh"; then
  echo "Backup unexpectedly accepted a symlink in a parent path component." >&2
  exit 1
fi
directory_mode="$(stat -c '%a' "$REAL_PARENT")"
[[ "$directory_mode" == "755" ]] || {
  echo "Rejected parent symlink changed target directory permissions." >&2
  exit 1
}
[[ ! -e "$REAL_PARENT/nested-backups" ]] || {
  echo "Rejected parent symlink created a nested backup destination." >&2
  exit 1
}

# The backup script must fail during preflight when cut is unavailable. Keep the
# synthetic destination absent to prove it fails before touching backup storage.
MISSING_CUT_BIN="$WORK_DIR/bin-without-cut"
MISSING_CUT_BACKUP_DIR="$WORK_DIR/missing-cut-backups"
mkdir -p "$MISSING_CUT_BIN"
for utility in pg_dump pg_restore psql sha256sum flock find; do
  utility_path="$(command -v "$utility")"
  ln -s "$utility_path" "$MISSING_CUT_BIN/$utility"
done
if PATH="$MISSING_CUT_BIN" \
  SAI_BACKUP_DIR="$MISSING_CUT_BACKUP_DIR" \
  PGSERVICE="$SAI_TEST_SOURCE_SERVICE" \
  PGSERVICEFILE="$PGSERVICEFILE" \
  /bin/bash "$ROOT/deploy/database/backup-sai-postgres.sh"; then
  echo "Backup unexpectedly passed preflight without cut." >&2
  exit 1
fi
[[ ! -e "$MISSING_CUT_BACKUP_DIR" ]] || {
  echo "Missing-cut preflight created the backup destination." >&2
  exit 1
}

# Test database names are generated locally and validated before being embedded
# as SQL string literals. psql variable interpolation is not applied to -c SQL.
database_exists() {
  local database_name="$1"
  if ! [[ "$database_name" =~ ^[A-Za-z_][A-Za-z0-9_]{0,62}$ ]]; then
    echo "Refusing to query an invalid test database identifier." >&2
    return 2
  fi
  psql "service=$SAI_TEST_RESTORE_SERVICE dbname=postgres" -X -A -t -v ON_ERROR_STOP=1 \
    -c "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = '$database_name')"
}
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
  exists="$(database_exists "$invalid_target")"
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
  exists="$(database_exists "$linked_target")"
  [[ "$exists" == "f" ]] || { echo "Symlink $linked_input created a database." >&2; exit 1; }
done

# A regular archive and manifest reached through a symlinked parent directory
# must also be rejected before the target database is created.
REAL_INPUT_PARENT="$WORK_DIR/real-input-parent"
LINKED_INPUT_PARENT="$WORK_DIR/linked-input-parent"
mkdir -p "$REAL_INPUT_PARENT"
cp "$BACKUP_FILE" "$REAL_INPUT_PARENT/backup.dump"
cp "$WORK_DIR/original.manifest" "$REAL_INPUT_PARENT/backup.manifest"
ln -s "$REAL_INPUT_PARENT" "$LINKED_INPUT_PARENT"
PARENT_SYMLINK_DB="${RESTORE_DB}_symlink_parent"
if SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
  SAI_RESTORE_DATABASE="$PARENT_SYMLINK_DB" \
  PGSERVICEFILE="$PGSERVICEFILE" PGPASSFILE="$PGPASSFILE" \
  bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$LINKED_INPUT_PARENT/backup.dump"; then
  echo "Restore unexpectedly accepted inputs under a symlinked parent directory." >&2
  exit 1
fi
exists="$(database_exists "$PARENT_SYMLINK_DB")"
[[ "$exists" == "f" ]] || {
  echo "Symlinked parent input created a target database." >&2
  exit 1
}

# A conventional leading ./ path is accepted after normalization. Internal
# dot-dot components are rejected even when they resolve back inside WORK_DIR.
RELATIVE_DB="${RESTORE_DB}_relative"
relative_backup="./backups/${BACKUP_FILE##*/}"
(
  cd "$WORK_DIR"
  SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
    SAI_RESTORE_DATABASE="$RELATIVE_DB" \
    PGSERVICEFILE="$PGSERVICEFILE" \
    PGPASSFILE="$PGPASSFILE" \
    bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$relative_backup"
)
relative_count="$(psql "service=$SAI_TEST_RESTORE_SERVICE dbname=$RELATIVE_DB" -X -A -t -v ON_ERROR_STOP=1 -c 'SELECT COUNT(*) FROM inventory_assets')"
[[ "$relative_count" == "2" ]] || { echo "Relative ./ restore did not preserve synthetic assets." >&2; exit 1; }

TRAVERSAL_DB="${RESTORE_DB}_dotdot"
traversal_backup="backups/../backups/${BACKUP_FILE##*/}"
if (
  cd "$WORK_DIR"
  SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
    SAI_RESTORE_DATABASE="$TRAVERSAL_DB" \
    PGSERVICEFILE="$PGSERVICEFILE" \
    PGPASSFILE="$PGPASSFILE" \
    bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$traversal_backup"
); then
  echo "Restore unexpectedly accepted an internal dot-dot path component." >&2
  exit 1
fi
exists="$(database_exists "$TRAVERSAL_DB")"
[[ "$exists" == "f" ]] || { echo "Dot-dot restore path created a database." >&2; exit 1; }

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
TAMPERED_DB="${RESTORE_DB}_tampered"
if SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
  SAI_RESTORE_DATABASE="$TAMPERED_DB" \
  PGSERVICEFILE="$PGSERVICEFILE" PGPASSFILE="$PGPASSFILE" \
  bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$TAMPERED_FILE"; then
  echo "Restore unexpectedly accepted a checksum-mismatched archive." >&2
  exit 1
fi
exists="$(database_exists "$TAMPERED_DB")"
[[ "$exists" == "f" ]] || { echo "Checksum-mismatched archive created a database." >&2; exit 1; }

# Existing databases are never overwritten.
createdb --maintenance-db="service=$SAI_TEST_RESTORE_SERVICE" "$EXISTING_DB"
psql "service=$SAI_TEST_RESTORE_SERVICE dbname=$EXISTING_DB" -X -v ON_ERROR_STOP=1 \
  -c 'CREATE TABLE restore_guard (id integer PRIMARY KEY); INSERT INTO restore_guard VALUES (1)'
if SAI_RESTORE_SERVICE="$SAI_TEST_RESTORE_SERVICE" \
  SAI_RESTORE_DATABASE="$EXISTING_DB" \
  PGSERVICEFILE="$PGSERVICEFILE" PGPASSFILE="$PGPASSFILE" \
  bash "$ROOT/deploy/database/restore-sai-postgres.sh" "$BACKUP_FILE"; then
  echo "Restore unexpectedly accepted an existing target database." >&2
  exit 1
fi
exists="$(database_exists "$EXISTING_DB")"
[[ "$exists" == "t" ]] || { echo "Existing target database was removed after rejection." >&2; exit 1; }
guard_count="$(psql "service=$SAI_TEST_RESTORE_SERVICE dbname=$EXISTING_DB" -X -A -t -v ON_ERROR_STOP=1 -c 'SELECT COUNT(*) FROM restore_guard')"
[[ "$guard_count" == "1" ]] || { echo "Existing target database contents changed after rejection." >&2; exit 1; }

echo "Backup/restore integration checks passed (synthetic assets only)."
