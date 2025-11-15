# CDN Environment Variables Reference

Complete reference for all environment variables used across the CDN system.

**Last Updated:** 2025-11-15

---

## 1. Main CDN API Server (`cdn/`)

**Binary:** `cdn`
**Default Port:** 8080
**Location:** `/media/jason/Array21/Development/gemini/cdn/cdn/`

### Server Configuration

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `PORT` | u16 | `8080` | Port for the CDN API server to listen on |
| `BIND_ADDRESS` | String | `127.0.0.1` | IP address to bind to (use `0.0.0.0` for all interfaces) |

### Database

| Variable | Type | Required | Description |
|----------|------|----------|-------------|
| `DATABASE_URL` | String | ✅ Yes | PostgreSQL connection string |

**Example:** `postgres://postgres:postgres@localhost:5433/media_cdn`

### Authentication & Security

| Variable | Type | Required | Description |
|----------|------|----------|-------------|
| `JWT_ACCESS_SECRET` | String | ✅ Yes | Secret key for signing JWT access tokens (base64) |
| `JWT_REFRESH_SECRET` | String | ✅ Yes | Secret key for signing JWT refresh tokens (base64) |
| `ACCESS_TOKEN_TTL_MIN` | i64 | `2` | Access token lifetime in minutes (recommended: 60) |
| `REFRESH_TOKEN_TTL_DAYS` | i64 | `30` | Refresh token lifetime in days |
| `ARGON2_PEPPER` | String | _(empty)_ | Optional pepper for password hashing |
| `ADMIN_TOKEN` | String | _(none)_ | Admin API authentication token |

### CORS

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `CORS_ALLOW_ORIGIN` | String | _(none)_ | Allowed origin for CORS (e.g., `http://localhost:3000`) |

### File Storage Paths

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `UPLOAD_PATH_IMAGES` | String | `./uploads/images` | Directory for image uploads |
| `UPLOAD_PATH_VIDEOS` | String | `./uploads/videos` | Directory for video uploads |
| `UPLOAD_PATH_DOCUMENTS` | String | `./uploads/documents` | Directory for document uploads |
| `UPLOAD_PATH_CODE` | String | `./uploads/code` | Directory for code file uploads |
| `UPLOAD_PATH_ARCHIVES` | String | `./uploads/archives` | Directory for archive uploads |
| `UPLOAD_PATH_PDFS` | String | `./uploads/pdfs` | Directory for PDF uploads |
| `UPLOAD_PATH_OTHERS` | String | `./uploads/others` | Directory for other file types |

### Storage Nodes

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `STORAGE_NODES` | String | _(none)_ | Comma-separated list of storage node URLs |
| `OBJECT_STORAGE_QUEUE_DIR` | String | _(disabled)_ | Directory for object storage queue (optional) |

**Example:** `http://localhost:8083,http://localhost:8084`

### Public URLs

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `PUBLIC_BASE_URL` | String | `http://127.0.0.1:8080` | Base URL for generating public file URLs |

---

## 2. Edge Server (`cdn-edge/`)

**Binary:** `cdn-edge`
**Default Port:** 8081
**Location:** `/media/jason/Array21/Development/gemini/cdn/cdn-edge/`

### Server Configuration

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `PORT` | u16 | `8081` | Port for the edge server to listen on |
| `HOSTNAME` | String | _(auto-detect)_ | Hostname for service registration |

### Origin & Registry

| Variable | Type | Required | Description |
|----------|------|----------|-------------|
| `ORIGIN_URL` | String | ✅ Yes | URL of the origin CDN API server |
| `REGISTRY_URL` | String | _(uses ORIGIN_URL)_ | URL of service registry (defaults to origin) |
| `ADMIN_TOKEN` | String | ✅ Yes | Admin token for authenticating with origin |

**Example:**
```bash
ORIGIN_URL=http://localhost:8080
REGISTRY_URL=http://localhost:8080
ADMIN_TOKEN=test123
```

### Cache Configuration

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `CACHE_DIR` | String | `./cache` | Directory for caching downloaded files |
| `CACHE_MAX_SIZE` | String | `100MB` | Maximum cache size (supports KB, MB, GB) |
| `CACHE_CLEANUP_INTERVAL` | u64 | `300` | Cache cleanup interval in seconds |

### Edge Identity

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `EDGE_ID` | String | `edge-test-local` | Unique identifier for this edge server |
| `GEO_LOCATION` | String | _(empty)_ | Geographic location in `lat,long` format |

**Example:** `GEO_LOCATION=40.7128,-74.0060` (New York City)

### Prefetching (Optional)

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `ENABLE_PREFETCH` | bool | `false` | Enable background prefetching of popular files |
| `PREFETCH_INTERVAL` | u64 | `60` | Prefetch check interval in seconds |

### Health Checks

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `HEALTH_CHECK_INTERVAL` | u64 | `30` | Health check report interval in seconds |

---

## 3. Storage Node (`cdn-storage/`)

**Binary:** `cdn-storage`
**Default Port:** 8082 (commonly 8083)
**Location:** `/media/jason/Array21/Development/gemini/cdn/cdn-storage/`

### Server Configuration

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `PORT` | u16 | `8082` | Port for the storage server to listen on |

### Storage Configuration

| Variable | Type | Required | Description |
|----------|------|----------|-------------|
| `STORAGE_DIR` | String | ✅ Yes | Directory where files will be stored |

**Example:** `/media/jason/Array21/Development/gemini/cdn/cdn-storage/storage`

### Logging

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `RUST_LOG` | String | `info` | Log level (debug, info, warn, error) |

---

## 4. Frontend (`frontend/`)

**Server:** Next.js
**Default Port:** 3000
**Location:** `/media/jason/Array21/Development/gemini/cdn/frontend/`

### API Configuration

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `NEXT_PUBLIC_API_URL` | String | `http://localhost:8080` | URL of the CDN API backend |

**File:** `.env.local`

---

## 5. GeoDNS Server (`geodns/`)

**Binary:** `geodns`
**Default Port:** 5354 (dev), 53 (prod)
**Location:** `/media/jason/Array21/Development/gemini/cdn/geodns/`

### Server Configuration

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `GEODNS_ENABLED` | bool | `false` | Enable/disable GeoDNS server (disabled by default) |
| `GEODNS_PORT` | u16 | `5354` | Port for DNS server (53 for prod, requires capabilities) |
| `GEODNS_BIND_ADDRESS` | String | `127.0.0.1` | IP to bind to (`0.0.0.0` for all interfaces) |

### DNS Configuration

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `GEODNS_DOMAIN` | String | `cdn.example.com.` | Domain to serve (must end with `.`) |
| `GEODNS_DEFAULT_IP` | String | `127.0.0.1` | Default IP for clients without geo data |

### Geographic Routing

| Variable | Type | Default | Description |
|----------|------|---------|-------------|
| `GEODNS_REGIONS` | String | _(empty)_ | Region definitions (format below) |
| `GEODNS_LOG_LEVEL` | String | `info` | Log level (debug, info, warn, error) |

**Region Format:** `name:ip:countries:priority[;name:ip:countries:priority]`

**Example:**
```bash
GEODNS_REGIONS=us-east:1.2.3.4:US,CA:30;eu-west:5.6.7.8:GB,FR,DE:25;asia:9.10.11.12:JP,CN,KR:20
```

- **name:** Region identifier
- **ip:** Edge server IP for this region
- **countries:** Comma-separated ISO 3166-1 alpha-2 country codes
- **priority:** Higher number = higher priority when multiple regions match

---

## Complete .env File Examples

### Main CDN (`cdn/.env`)

```bash
# Database
DATABASE_URL=postgres://postgres:postgres@localhost:5433/media_cdn

# Server
PORT=8080
BIND_ADDRESS=127.0.0.1

# JWT Authentication
JWT_ACCESS_SECRET=65MMJ53V6RZ6Op7n1JhKnuxUt7ixlNTmZ0dDL6g/puI=
JWT_REFRESH_SECRET=4ZOsgHlfvOWMuGBZ6p6LLrnROADRtFkWrXbB7kItis0=
ACCESS_TOKEN_TTL_MIN=60
REFRESH_TOKEN_TTL_DAYS=30

# File Uploads
UPLOAD_PATH_IMAGES=./uploads/images
UPLOAD_PATH_VIDEOS=./uploads/videos
UPLOAD_PATH_DOCUMENTS=./uploads/documents
UPLOAD_PATH_CODE=./uploads/code
UPLOAD_PATH_ARCHIVES=./uploads/archives
UPLOAD_PATH_PDFS=./uploads/pdfs
UPLOAD_PATH_OTHERS=./uploads/others

# Server Configuration
PUBLIC_BASE_URL=http://127.0.0.1:8080
ADMIN_TOKEN=local-admin-token
CORS_ALLOW_ORIGIN=http://localhost:3000

# Storage Nodes
STORAGE_NODES=http://localhost:8083
```

### Edge Server (`cdn-edge/.env`)

```bash
# Server
PORT=8081

# Origin/Registry
ORIGIN_URL=http://localhost:8080
REGISTRY_URL=http://localhost:8080
ADMIN_TOKEN=test123

# Cache
CACHE_DIR=./cache
CACHE_MAX_SIZE=100MB
CACHE_CLEANUP_INTERVAL=300

# Edge Identity
EDGE_ID=edge-test-local
GEO_LOCATION=40.7128,-74.0060

# Features
ENABLE_PREFETCH=false
PREFETCH_INTERVAL=60
HEALTH_CHECK_INTERVAL=30
```

### Storage Node (`cdn-storage/.env`)

```bash
# Server
PORT=8083

# Storage
STORAGE_DIR=/media/jason/Array21/Development/gemini/cdn/cdn-storage/storage

# Logging
RUST_LOG=info
```

### Frontend (`frontend/.env.local`)

```bash
NEXT_PUBLIC_API_URL=http://localhost:8080
```

### GeoDNS (`geodns/.env`)

```bash
# Disabled by default - uncomment to enable
GEODNS_ENABLED=false
GEODNS_PORT=5354
GEODNS_BIND_ADDRESS=127.0.0.1
GEODNS_DOMAIN=cdn.example.com.
GEODNS_DEFAULT_IP=127.0.0.1
GEODNS_LOG_LEVEL=info

# Geographic regions (example)
# GEODNS_REGIONS=us-east:1.2.3.4:US,CA:30;eu-west:5.6.7.8:GB,FR,DE:25
```

---

## Port Summary

| Service | Default Port | Configurable Via | Production Port |
|---------|--------------|------------------|-----------------|
| **Main CDN API** | 8080 | `PORT` | 8080 or 443 (with reverse proxy) |
| **Edge Server** | 8081 | `PORT` | 80/443 (multiple instances) |
| **Storage Node** | 8082/8083 | `PORT` | Any (multiple instances) |
| **Frontend** | 3000 | Next.js config | 80/443 (via reverse proxy) |
| **GeoDNS** | 5354 (dev) | `GEODNS_PORT` | 53 (requires CAP_NET_BIND_SERVICE) |
| **PostgreSQL** | 5433 | Database config | 5432 |

---

## Environment Variable Priority

1. **Process Environment** - Set via shell or systemd
2. **.env File** - Local development configuration
3. **Default Values** - Hardcoded fallbacks in source

---

## Security Notes

- **Never commit** `.env` files containing secrets to version control
- Use `.env.example` as templates
- Rotate `JWT_ACCESS_SECRET` and `JWT_REFRESH_SECRET` regularly
- In production, use environment variables or secret management systems
- Limit `CORS_ALLOW_ORIGIN` to trusted domains only
- Use strong `ADMIN_TOKEN` values in production

---

## Quick Reference Commands

### Check Current Configuration
```bash
# Main CDN
cd cdn && grep -E "PORT|BIND_ADDRESS|DATABASE_URL" .env

# Edge Server
cd cdn-edge && grep -E "PORT|ORIGIN_URL" .env

# Storage Node
cd cdn-storage && grep -E "PORT|STORAGE_DIR" .env
```

### Start with Custom Port
```bash
# Main CDN on port 9000
PORT=9000 cargo run --bin cdn

# Edge on port 9001
PORT=9001 cargo run --release

# Storage on port 9002
PORT=9002 cargo run --release
```

---

**Generated:** 2025-11-15
**CDN Version:** Development
**Maintained by:** System Documentation
