# CDN Project Structure - Complete File Map

## Directory Layout

```
cdn/
├── src/
│   ├── main.rs                    # HTTP server setup, routes, middleware
│   ├── auth.rs                    # JWT generation/validation, password hashing
│   ├── cache.rs                   # Moka LRU cache for metadata, checksums, slugs
│   ├── db.rs                      # PostgreSQL R2D2 connection pool
│   ├── schema.rs                  # Diesel auto-generated table definitions
│   ├── models.rs                  # Diesel ORM models for all 9 database tables
│   ├── job_processor.rs           # Async image processing queue & worker
│   ├── health_monitor.rs          # Background storage node health checks
│   ├── analytics.rs               # File access logging (fire-and-forget async)
│   ├── notification.rs            # Event pub/sub service (webhooks placeholder)
│   │
│   ├── handlers/                  # HTTP request handlers
│   │   ├── mod.rs                 # Handler exports, access control utilities
│   │   ├── auth.rs                # register, login, refresh, logout, me
│   │   │
│   │   ├── files/
│   │   │   ├── mod.rs             # Files handler exports
│   │   │   ├── upload.rs          # POST /upload - multipart, dedup, storage selection
│   │   │   ├── download.rs        # GET /files/{id} - streaming, access logging
│   │   │   ├── delete.rs          # DELETE /files/{id} - ownership check
│   │   │   ├── metadata.rs        # GET /files - list, pagination
│   │   │   ├── image.rs           # POST /admin/reprocess-image/{id}
│   │   │   ├── storage.rs         # Storage node selection algorithm
│   │   │   └── helpers.rs         # Sanitize filename, dedup lookup, cache invalidation
│   │   │
│   │   ├── short_links.rs         # Short URL creation and resolution
│   │   └── stats.rs               # User stats, cache stats, cleanup
│   │
│   ├── types/
│   │   ├── mod.rs                 # Type re-exports
│   │   ├── config.rs              # AppConfig, ResizePreset, VideoPreset
│   │   ├── requests.rs            # DTO structs for request bodies
│   │   ├── responses.rs           # DTO structs for response bodies
│   │   └── internal.rs            # Internal types (VariantInfo, etc.)
│   │
│   └── bin/
│       └── object_storage_worker.rs  # (Unused) placeholder for worker service
│
├── migrations/
│   ├── 00000000000000_diesel_initial_setup/
│   ├── 2025-10-28-164604-0000_create_files/
│   ├── 2025-10-28-173727-0000_change_uploaded_at_to_timestamptz/
│   ├── 2025-10-28-175606-0000_add_processed_image_paths/
│   ├── 2025-10-31-000000_create_image_variants/
│   ├── 2025-11-01-000000_create_short_links/
│   ├── 2025-11-02-000001_create_users_and_refresh_tokens/
│   ├── 2025-11-02-000002_alter_files_add_owner_and_visibility/
│   ├── 2025-11-02-000003_unique_short_links_slug/
│   ├── 2025-11-07-034651-0000_create_file_locations/
│   └── 2025-11-09-174847-0000_create_storage_nodes_and_analytics/
│
├── Cargo.toml                     # Rust dependencies (actix, diesel, image, etc.)
├── Cargo.lock
├── diesel.toml                    # Diesel ORM configuration
│
├── DOCUMENTATION/
├── CODEBASE_ARCHITECTURE.md      # DETAILED analysis (this repo)
├── ARCHITECTURE_SUMMARY.txt      # EXECUTIVE summary (this repo)
├── PROJECT_STRUCTURE.md          # FILE MAP (this document)
│
└── target/                        # Build artifacts (debug & release)

---

cdn-storage/
├── src/
│   ├── main.rs                    # HTTP server setup (Port 8082)
│   ├── disk.rs                    # Disk usage stats, file counting
│   ├── range.rs                   # HTTP Range header parsing
│   ├── metrics.rs                 # Metrics struct and initialization
│   │
│   └── handlers/
│       ├── mod.rs                 # Handler exports
│       ├── storage.rs             # PUT, GET, DELETE /chunks/{checksum}
│       ├── health.rs              # GET /health - disk stats, uptime
│       └── metrics.rs             # GET /metrics - request counters
│
├── Cargo.toml                     # Minimal dependencies (actix, tokio, sha2)
├── Cargo.lock
│
└── target/                        # Build artifacts

---

cdn-edge/
├── (Edge server - separate CDN node for geographic distribution)

---

frontend/
├── (Web UI - separate React/Vue project)

---

ROOT LEVEL:
├── README.md                      # Project overview
├── PROJECT_SUMMARY.md             # High-level architecture
├── REFACTORING_GUIDE.md           # Code organization and patterns
├── SECURITY_FIXES.md              # Security implementation details
├── PERFORMANCE.md                 # Performance benchmarks & notes
├── DISTRIBUTED_STORAGE.md         # Storage architecture details
├── NEW_FEATURES.md                # Recent additions
├── QUICKSTART.md                  # Getting started guide
├── ANALYSIS_SUMMARY.txt
├── ANALYSIS_INDEX.md
├── CDN_ANALYSIS_REPORT.md
├── BUILD_STATUS.md
├── FINAL_STATUS.md
├── IMAGE_PROCESSING_DEBUG.md      # Debugging image processing
│
├── scripts/                       # Utility scripts
│   └── ...
│
├── .env.example                   # Environment variables template
├── .gitignore
│ 
└── geodns/                        # (Geographic DNS server)

---
```

## File Dependencies

### Core Request Flow (Upload)
```
main.rs
  └─ handlers/mod.rs
      └─ handlers/files/upload.rs
          ├─ helpers.rs (sanitize, dedup check)
          ├─ storage.rs (select node)
          ├─ models.rs (File, NewFile)
          ├─ job_processor.rs (submit ProcessImage job)
          └─ notification.rs (publish event)
```

### Core Request Flow (Download)
```
main.rs
  └─ handlers/mod.rs
      └─ handlers/files/download.rs
          ├─ auth.rs (verify JWT)
          ├─ cache.rs (lookup metadata)
          ├─ models.rs (File, FileLocation)
          └─ analytics.rs (log access)
```

### Core Request Flow (Auth)
```
main.rs
  └─ handlers/mod.rs
      └─ handlers/auth.rs
          └─ auth.rs (validate, hash, mint JWT)
```

### Background Tasks
```
main.rs
  ├─ health_monitor.rs
  │   └─ storage_nodes table query
  ├─ job_processor.rs
  │   ├─ image.rs (process_image)
  │   ├─ models.rs (NewImageVariantRecord)
  │   └─ image-rs (image processing)
  └─ analytics.rs (spawned from handlers)
      └─ file_access_logs insert
```

## Module Responsibilities

### auth.rs (150 LOC)
**Purpose:** Authentication and cryptography
- `validate_email()` - Email format validation
- `validate_password()` - Strong password requirements
- `hash_password()` - Argon2 with salt + pepper
- `verify_password()` - Compare hash
- `mint_access()` - Generate JWT access token (15 min TTL)
- `mint_refresh()` - Generate JWT refresh token (30 day TTL)
- `verify_access()` - Validate JWT
- `verify_refresh()` - Validate refresh JWT
- `UserAuth` - Actix extractor for protected routes
- `extract_user_agent()` - Get User-Agent header

### cache.rs (200+ LOC)
**Purpose:** In-memory caching layer
- `CachedFileMetadata` - Struct for cached file info
- `CacheMetrics` - Hit/miss tracking
- `FileCache` - Main cache with 3 sub-caches:
  - file_metadata (10K capacity)
  - checksum_to_id (20K capacity)
  - slug_to_target (5K capacity)
- Methods: get/set for each cache, invalidate, warmup

### models.rs (220 LOC)
**Purpose:** Database ORM models
Tables represented:
- `File` / `NewFile` - Main file records
- `User` / `NewUser` - User accounts
- `RefreshToken` / `NewRefreshToken` - Token tracking
- `ImageVariantRecord` / `NewImageVariantRecord` - Processed variants
- `ShortLink` / `NewShortLink` - Short URLs
- `FileLocation` / `NewFileLocation` - File-to-node mapping
- `StorageNode` / `NewStorageNode` - Storage nodes
- `FileAccessLog` / `NewFileAccessLog` - Analytics
- `UserQuota` / `NewUserQuota` - Storage/bandwidth limits

### job_processor.rs (250+ LOC)
**Purpose:** Async task queue for image processing
- `Job` enum - Command pattern for tasks
- `JobProcessor` - Public API (submit jobs)
- `Worker` struct - Internal worker task
- `process_image_sync()` - CPU-bound image work
- `generate_thumbnail()` - 128x128 thumbnail
- `generate_variants()` - WebP, AVIF, resized
- `save_variants_to_db()` - Persist to database

### health_monitor.rs (150+ LOC)
**Purpose:** Background storage node monitoring
- `HealthMonitor` - Task spawned on startup
- `check_all_nodes()` - Poll all nodes every 30 seconds
- `check_node_health()` - HTTP health check
- `update_node_health()` - Persist health status

### handlers/auth.rs (250+ LOC)
**Purpose:** Authentication endpoints
- `register()` - POST /auth/register (email + password)
- `login()` - POST /auth/login (email + password)
- `refresh_token()` - POST /auth/refresh (token rotation)
- `logout()` - POST /auth/logout (revoke token)
- `me()` - GET /auth/me (current user)

### handlers/files/upload.rs (250+ LOC)
**Purpose:** File upload with multipart handling
- `upload_file()` - Main handler
  - Parse multipart stream
  - Calculate SHA256
  - Check deduplication
  - Select storage node
  - PUT to storage node
  - Insert metadata
  - Queue image processing

### handlers/files/download.rs (150+ LOC)
**Purpose:** File download and streaming
- `download_file()` - GET /files/{id}
  - Visibility check
  - Access logging
  - Stream from storage node
- `internal_get_file()` - GET /internal/v1/files/{id}
  - Admin token check
  - Used by edge servers

### handlers/files/storage.rs (50 LOC)
**Purpose:** Storage node selection algorithm
- `select_storage_node()` - Smart node selection
  - Query healthy nodes from database
  - Order by available_bytes DESC
  - Fallback to random from config

## Database Schema Relationships

```
files (PK: id)
  ├─ FK: owner_user_id → users(id)
  ├─ FK (implied): checksum → file_locations
  ├─ 1:N → image_variants(file_id)
  ├─ 1:N → file_access_logs(file_id)
  └─ 1:N → short_links(file_id)

users (PK: id)
  ├─ 1:N → files(owner_user_id)
  ├─ 1:N → refresh_tokens(user_id)
  ├─ 1:N → file_access_logs(user_id)
  └─ 1:1 → user_quotas(user_id)

refresh_tokens (PK: id)
  └─ FK: user_id → users(id)

image_variants (PK: id)
  └─ FK: file_id → files(id)

short_links (PK: id)
  ├─ FK: file_id → files(id) [nullable]
  └─ FK: variant_id → image_variants(id) [nullable]

file_access_logs (PK: id)
  ├─ FK: file_id → files(id)
  └─ FK: user_id → users(id)

file_locations (PK: id)
  ├─ FK (implied): file_checksum → files(checksum)
  └─ FK (implied): storage_node_url → storage_nodes(url)

storage_nodes (PK: id)
  └─ 1:N ← file_locations(storage_node_url)

user_quotas (PK: user_id)
  └─ FK: user_id → users(id)
```

## Configuration Files

### Cargo.toml (CDN Origin)
**Key Dependencies:**
- `actix-web` 4.11 - HTTP server
- `actix-governor` 0.5 - Rate limiting
- `actix-web-prom` 0.7 - Prometheus metrics
- `diesel` 2.3.3 - ORM with PostgreSQL support
- `tokio` 1.48 - Async runtime
- `moka` 0.12 - LRU cache
- `image` 0.25.8 - Image processing (WebP, AVIF)
- `sha2` 0.10 - SHA256 hashing
- `argon2` 0.5.3 - Password hashing
- `jsonwebtoken` 9.3 - JWT
- `reqwest` 0.11 - HTTP client

### Cargo.toml (Storage Node)
**Minimal Dependencies:**
- `actix-web` 4 - HTTP server
- `tokio` 1 - Async runtime
- `sha2` 0.10 - SHA256 hashing
- `sys-info` 0.9 - Disk stats

### diesel.toml
```toml
[migrations_directory]
dir = "migrations"
```

## Code Statistics

```
cdn/src/
├─ main.rs: 190 lines (routes, middleware, startup)
├─ auth.rs: 150 lines (auth logic)
├─ cache.rs: 200+ lines (LRU cache)
├─ db.rs: 18 lines (connection pool)
├─ models.rs: 220 lines (ORM models)
├─ schema.rs: 140 lines (Diesel schema)
├─ job_processor.rs: 250+ lines (image processing queue)
├─ health_monitor.rs: 150+ lines (node health checks)
├─ analytics.rs: 70 lines (access logging)
├─ notification.rs: 50 lines (webhooks stub)
│
├─ handlers/auth.rs: 250+ lines (5 endpoints)
├─ handlers/mod.rs: 40 lines (exports, utilities)
│
├─ handlers/files/upload.rs: 250+ lines
├─ handlers/files/download.rs: 150+ lines
├─ handlers/files/delete.rs: ~100 lines
├─ handlers/files/metadata.rs: ~150 lines
├─ handlers/files/image.rs: ~100 lines
├─ handlers/files/storage.rs: 50 lines
├─ handlers/files/helpers.rs: ~75 lines
│
├─ handlers/short_links.rs: ~150 lines
├─ handlers/stats.rs: ~100 lines
│
├─ types/config.rs: 200+ lines
├─ types/requests.rs: ~100 lines
├─ types/responses.rs: ~40 lines
└─ types/internal.rs: ~50 lines

TOTAL: ~3,500 lines

cdn-storage/src/
├─ main.rs: 60 lines
├─ handlers/storage.rs: 240 lines
├─ handlers/health.rs: 70 lines
├─ handlers/metrics.rs: 20 lines
├─ disk.rs: 30 lines
├─ range.rs: ~50 lines
└─ metrics.rs: 30 lines

TOTAL: ~500 lines

MIGRATIONS: ~400 lines SQL

GRAND TOTAL: ~4,400 lines
```

## Key Imports & Patterns

### Common Imports (handlers)
```rust
use actix_web::{web, HttpRequest, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::OptionalExtension;
use tracing::{error, info, warn, instrument};
```

### Common Handler Pattern
```rust
#[instrument(skip(pool, config, req))]  // Structured logging
pub async fn handler(
    path: web::Path<i32>,
    pool: web::Data<Pool<...>>,
    config: web::Data<AppConfig>,
    req: HttpRequest,
) -> impl Responder {
    // 1. Extract & validate input
    // 2. Check authorization (optional)
    // 3. Get DB connection
    // 4. Execute query in blocking task
    // 5. Return response
}
```

### Common Blocking Pattern
```rust
let pool_clone = pool.clone();
let value = web::block(move || {
    let mut conn = pool_clone.get()?;
    // Diesel query here
    Ok(result)
})
.await
.map_err(...)?;
```

## Performance Hotspots

### Caches Hit Frequently
- File metadata (GET /files/{id})
- Checksum lookups (POST /upload dedup)
- Short link resolution (GET /s/{slug})

### Database Hotspots
- user lookup (login)
- file query (download, visibility check)
- storage_nodes ordered query (upload)

### CPU-Bound Operations
- Image processing (background task)
- SHA256 hashing (upload, storage node)
- Password hashing (auth)

### I/O Operations
- Storage node file writes (PUT /chunks)
- Storage node file reads (GET /chunks)
- Health check HTTP requests (every 30s)
