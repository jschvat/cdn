#!/usr/bin/env bash

set -euo pipefail

if [[ "${DEBUG_BACKUP:-}" == "1" ]]; then
  set -x
fi

if ! command -v pg_dump >/dev/null 2>&1; then
  echo "pg_dump is required but not found in PATH." >&2
  exit 1
fi

if ! command -v rsync >/dev/null 2>&1; then
  echo "rsync is required but not found in PATH." >&2
  exit 1
fi

DATABASE_URL=${DATABASE_URL:?DATABASE_URL must be set (e.g. postgres://user:password@host:port/dbname)}
BACKUP_REMOTE=${BACKUP_REMOTE:?BACKUP_REMOTE must be set (e.g. user@backup.example.com)}
BACKUP_REMOTE_PATH=${BACKUP_REMOTE_PATH:?BACKUP_REMOTE_PATH must be set (remote directory)}
UPLOAD_ROOT=${UPLOAD_ROOT:-./uploads}
BACKUP_SSH_PORT=${BACKUP_SSH_PORT:-22}
BACKUP_KEEP_LOCAL=${BACKUP_KEEP_LOCAL:-0}

if [[ ! -d "$UPLOAD_ROOT" ]]; then
  echo "UPLOAD_ROOT directory '$UPLOAD_ROOT' does not exist." >&2
  exit 1
fi

timestamp=$(date -u +"%Y%m%dT%H%M%SZ")
tmpdir=$(mktemp -d)
cleanup() {
  if [[ "${BACKUP_KEEP_LOCAL}" != "1" ]]; then
    rm -rf "$tmpdir"
  fi
}
trap cleanup EXIT

echo "[backup] Writing artefacts to $tmpdir"

db_dump="$tmpdir/db-$timestamp.sql.gz"
echo "[backup] Creating PostgreSQL dump -> $db_dump"
pg_dump "$DATABASE_URL" | gzip >"$db_dump"

uploads_archive="$tmpdir/uploads-$timestamp.tar.gz"
echo "[backup] Archiving uploads ($UPLOAD_ROOT) -> $uploads_archive"
tar -C "$UPLOAD_ROOT" -czf "$uploads_archive" .

manifest="$tmpdir/manifest-$timestamp.json"
cat >"$manifest" <<JSON
{
  "timestamp_utc": "$timestamp",
  "database_dump": "$(basename "$db_dump")",
  "uploads_archive": "$(basename "$uploads_archive")",
  "database_url": "${DATABASE_URL%%\?*}",
  "upload_root": "$(realpath "$UPLOAD_ROOT")"
}
JSON

echo "[backup] Syncing artefacts to $BACKUP_REMOTE:$BACKUP_REMOTE_PATH"
ssh -p "$BACKUP_SSH_PORT" "$BACKUP_REMOTE" "mkdir -p '$BACKUP_REMOTE_PATH'"
rsync -az -e "ssh -p $BACKUP_SSH_PORT" "$tmpdir/" "$BACKUP_REMOTE:$BACKUP_REMOTE_PATH/"

echo "[backup] Backup completed successfully."
if [[ "${BACKUP_KEEP_LOCAL}" == "1" ]]; then
  echo "[backup] Local artefacts retained at $tmpdir"
fi
