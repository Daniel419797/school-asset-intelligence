#!/usr/bin/env bash
set -Eeuo pipefail
umask 077

: "${PGSERVICEFILE:?Set PGSERVICEFILE to the protected libpq service file}"
: "${SAI_RESTORE_SERVICE:?Set SAI_RESTORE_SERVICE to a libpq service alias with database-creation privileges}"
: "${SAI_RESTORE_DATABASE:?Set SAI_RESTORE_DATABASE to a NEW database name}"

if [[ $# -ne 1 ]]; then
  echo "Usage: $0 /path/to/sai-postgres-TIMESTAMP.dump" >&2
  exit 2
fi

backup_file="$1"
# Accept the conventional leading ./ form, then anchor relative paths to the
# physical working directory so each component can be checked unambiguously.
while [[ "$backup_file" == ./* ]]; do
  backup_file="${backup_file#./}"
done
if [[ "$backup_file" != /* ]]; then
  backup_file="$(pwd -P)/$backup_file"
fi
manifest_file="${backup_file%.dump}.manifest"

for command in pg_restore psql createdb dropdb sha256sum sed cut; do
  command -v "$command" >/dev/null 2>&1 || { echo "Missing required command: $command" >&2; exit 2; }
done

reject_symlink_path_components() {
  local input_path="$1"
  local path_prefix=""
  local path_part
  local -a path_parts
  IFS='/' read -r -a path_parts <<< "$input_path"
  for path_part in "${path_parts[@]}"; do
    [[ -z "$path_part" ]] && continue
    if [[ "$path_part" == "." || "$path_part" == ".." ]]; then
      echo "Restore input paths must not contain dot path components." >&2
      return 1
    fi
    path_prefix+="/$path_part"
    if [[ -L "$path_prefix" ]]; then
      echo "Restore input paths must not contain symbolic-link path components." >&2
      return 1
    fi
  done
}

# Reject symlinks in parent directories as well as at the leaf. A regular
# file reached through a symlinked parent is still an unsafe restore input.
reject_symlink_path_components "$backup_file"
reject_symlink_path_components "$manifest_file"

if [[ ! -f "$backup_file" || -L "$backup_file" || ! -f "$manifest_file" || -L "$manifest_file" ]]; then
  echo "Backup and manifest must both be regular, non-symlink files." >&2
  exit 1
fi

if ! [[ "$SAI_RESTORE_DATABASE" =~ ^[A-Za-z_][A-Za-z0-9_]{0,62}$ ]]; then
  echo "SAI_RESTORE_DATABASE must be a simple PostgreSQL identifier (1–63 characters)." >&2
  exit 2
fi

# Validate the manifest schema before trusting any metadata or invoking pg_restore.
manifest_format="$(sed -n 's/^format=//p' "$manifest_file")"
if [[ "$manifest_format" != "postgres-custom" ]]; then
  echo "Manifest format is missing or unsupported; refusing to restore." >&2
  exit 1
fi

expected_checksum="$(sed -n 's/^sha256=//p' "$manifest_file")"
if ! [[ "$expected_checksum" =~ ^[[:xdigit:]]{64}$ ]]; then
  echo "Manifest must contain exactly one valid 64-character SHA-256 checksum." >&2
  exit 1
fi
# Hexadecimal digests are case-insensitive; normalize before comparing with sha256sum.
expected_checksum="${expected_checksum,,}"
actual_checksum="$(sha256sum "$backup_file" | cut -d' ' -f1)"
if [[ "$actual_checksum" != "$expected_checksum" ]]; then
  echo "Backup checksum mismatch; refusing to restore." >&2
  exit 1
fi

pg_restore --list "$backup_file" >/dev/null
maintenance_connection="service=$SAI_RESTORE_SERVICE dbname=postgres"
exists="$(psql "$maintenance_connection" -X -A -t -v ON_ERROR_STOP=1 -c "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = '$SAI_RESTORE_DATABASE')")"
if [[ "$exists" == "t" ]]; then
  echo "Target database already exists. Restore never overwrites an existing database." >&2
  exit 1
fi

echo "Creating fresh target database: $SAI_RESTORE_DATABASE"
createdb --maintenance-db="$maintenance_connection" "$SAI_RESTORE_DATABASE"
target_connection="service=$SAI_RESTORE_SERVICE dbname=$SAI_RESTORE_DATABASE"

if ! pg_restore --single-transaction --exit-on-error --no-owner --no-acl --dbname="$target_connection" "$backup_file"; then
  echo "Restore failed. Removing the fresh target database created by this script." >&2
  dropdb --maintenance-db="$maintenance_connection" --if-exists "$SAI_RESTORE_DATABASE" || true
  exit 1
fi

if ! inventory_table="$(psql "$target_connection" -X -A -t -v ON_ERROR_STOP=1 -c "SELECT to_regclass('public.inventory_assets') IS NOT NULL")"; then
  echo "Restore verification query failed; removing the target database." >&2
  dropdb --maintenance-db="$maintenance_connection" --if-exists "$SAI_RESTORE_DATABASE" || true
  exit 1
fi
if [[ "$inventory_table" != "t" ]]; then
  echo "Restore completed but the inventory_assets table is missing; removing the invalid target." >&2
  dropdb --maintenance-db="$maintenance_connection" --if-exists "$SAI_RESTORE_DATABASE" || true
  exit 1
fi

if ! asset_count="$(psql "$target_connection" -X -A -t -v ON_ERROR_STOP=1 -c 'SELECT COUNT(*) FROM inventory_assets')"; then
  echo "Inventory verification failed; removing the target database." >&2
  dropdb --maintenance-db="$maintenance_connection" --if-exists "$SAI_RESTORE_DATABASE" || true
  exit 1
fi
echo "Restore verified. Target database: $SAI_RESTORE_DATABASE"
echo "Canonical inventory assets restored: $asset_count"
echo "The source database was not modified."
