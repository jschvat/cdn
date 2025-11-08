# CDN Backend Overview

This Actix + Diesel service accepts media uploads, generates multiple web-ready
derivatives, and serves/streams the resulting assets. Highlights:

- **Multi-size images** – Original uploads are resized with Lanczos3 into a
  configurable set of JPEG "web" variants plus a 128px PNG thumbnail and a
  lossless WebP copy. Generated assets live under hashed directories and are
  recorded in the new `image_variants` table.
- **Configurable presets** – Control which web sizes are produced with
  `IMAGE_WEB_PRESETS` (e.g. `web-1920:1920x1080@82,web-1280:1280x720@80`). The
  `/upload` endpoint also accepts `?variants=` to request a subset per upload.
- **Metadata persistence** – Variant dimensions, MIME types, and paths are
  persisted for downstream services. Every upload response includes an
  `image_variants` array mirroring what was written to the database.
- **Lifecycle management** – `DELETE /files/{id}` removes the original file,
  all derived variants, and their metadata in a single call.
- **Object storage hooks** – If `OBJECT_STORAGE_BUCKET` is set, the service
  emits upload jobs. Provide `OBJECT_STORAGE_QUEUE_DIR` to drop JSON payloads
  that an external worker can drain and push to S3/MinIO/etc.

## Key Environment Variables

| Name | Purpose | Default |
| ---- | ------- | ------- |
| `CORS_ALLOW_ORIGIN` | Allowed browser origin for uploads | `http://localhost:5173` |
| `IMAGE_WEB_PRESETS` | Comma-separated preset list (`label:WIDTHxHEIGHT@QUALITY`) | `web-1920`, `web-1280`, `web-800` |
| `OBJECT_STORAGE_BUCKET` | Enables object storage job generation | unset |
| `OBJECT_STORAGE_QUEUE_DIR` | Directory to spool JSON jobs for a worker | unset |
| `PUBLIC_BASE_URL` | Optional absolute base for short URLs (e.g. `https://cdn.example`) | unset |
| `ADMIN_TOKEN` | Bearer token required for admin operations and short link creation | unset |

Set `VITE_API_BASE_URL` in `frontend/.env` if the backend is not running on the
default `127.0.0.1:8080`.

## API Surface

- `POST /upload?variants=web-1920,web-800`
  - Multipart uploads (`files` field) with optional variant selection.
  - Response includes `inserted`, `deduplicated`, `errors`, and the new
    `image_variants` collection showing every generated asset.
- `GET /files/{id}` – Streams the stored file (and honours pre-compressed
  variants).
- `GET /files/{id}/variants` – Returns all persisted image variants for the
  given file.
- `POST /files/{id}/short-links` – Admin-only; creates a time-limited short URL
  targeting the original file or a specific variant. Include
  `Authorization: Bearer $ADMIN_TOKEN`. Supports `expires_in_seconds` and
  `variant_label/variant_id` in the JSON body.
- `GET /s/{slug}` – Resolves short URLs, enforcing expiry and serving the
  requested asset inline.
- `DELETE /files/{id}` – Removes the file record and all derivative artifacts.
- `POST /admin/cleanup` – Admin-only endpoint that removes missing variant
  records and prunes expired short links. Requires the admin bearer token.
- `GET /media/...` – Static file hosting for previously generated assets.
- `GET /metrics` – Prometheus export.

## Background Processing

When both `OBJECT_STORAGE_BUCKET` and `OBJECT_STORAGE_QUEUE_DIR` are present the
service writes queue files such as:

```json
{
  "bucket": "cdn-assets",
  "endpoint": "https://s3.example.com",
  "region": "us-east-1",
  "prefix": "uploads",
  "checksum": "b3a7…",
  "remote_key": "images/ab/cd/uuid-filename.jpg",
  "local_path": "/absolute/path/to/uploads/images/...",
  "queued_at": "2025-10-31T22:15:11.123Z"
}
```

A worker can poll this directory, push the asset to object storage, and delete
the job file once complete. A sample polling binary ships with the repo:

```bash
OBJECT_STORAGE_QUEUE_DIR=./queue cargo run --bin object_storage_worker
```

## Backups

The repository includes a convenience script that packages both the PostgreSQL
database and the uploads directory, then syncs them to a remote server (which
can be another host running the same software).

```bash
# Required environment variables:
#   DATABASE_URL              postgres://user:password@host:port/db
#   BACKUP_REMOTE             remote ssh target, e.g. user@backup.example.com
#   BACKUP_REMOTE_PATH        remote directory, e.g. /srv/cdn/backups
# Optional:
#   UPLOAD_ROOT               path to media root (defaults to ./uploads)
#   BACKUP_SSH_PORT           SSH port (defaults to 22)
#   BACKUP_KEEP_LOCAL=1       retain artefacts locally in the temp dir

./scripts/backup_to_remote.sh
```

The script creates the following artefacts per run:

- `db-<timestamp>.sql.gz` – gzip-compressed `pg_dump` output.
- `uploads-<timestamp>.tar.gz` – tarball of the `UPLOAD_ROOT` directory.
- `manifest-<timestamp>.json` – metadata describing the backup.

On the remote server the files are placed beneath `BACKUP_REMOTE_PATH`. You can
restore them by scp/rsyncing back and applying with `psql` and `tar`.

## Database Migrations

- `2025-10-31-000000_create_image_variants` – introduces the
  `image_variants` table for derivative metadata.

Run migrations via `diesel migration run` before booting the backend.
