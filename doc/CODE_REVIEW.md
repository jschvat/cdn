# CDN Code Review - Priority List

**Review Date:** 2025-11-11
**Codebase:** Distributed CDN System (Rust/Actix-web)
**Components:** Origin Server + Storage Nodes

---

## Executive Summary

The codebase shows solid architectural foundations with good separation of concerns, distributed architecture, and production-ready features like caching, health monitoring, and async job processing. However, there are **critical security vulnerabilities**, **reliability gaps**, and **performance opportunities** that need attention.

**Overall Grade: B-** (Good foundation, critical issues need addressing)

---

## 🔴 PRIORITY 1: CRITICAL SECURITY ISSUES

### 1.1 No Authentication on Storage Node Endpoints ⚠️ CRITICAL
**Location:** `cdn-storage/src/handlers/storage.rs`
**Issue:** Storage nodes accept PUT/DELETE requests without any authentication.

```rust
pub async fn put_chunk(checksum: web::Path<String>, ...) -> impl Responder {
    // No authentication check!
    // Anyone can upload arbitrary data
}

pub async fn delete_chunk(checksum: web::Path<String>, ...) -> impl Responder {
    // No authentication check!
    // Anyone can delete any file
}
```

**Impact:**
- Attackers can fill storage with garbage data (DoS)
- Attackers can delete legitimate files
- Bypass all CDN access controls

**Fix:**
```rust
// Add admin token verification
fn verify_admin_token(req: &HttpRequest, expected_token: &str) -> bool {
    req.headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|token| token == expected_token)
        .unwrap_or(false)
}

pub async fn put_chunk(
    req: HttpRequest,
    checksum: web::Path<String>,
    config: web::Data<AppConfig>,
    // ...
) -> impl Responder {
    if !verify_admin_token(&req, &config.admin_token) {
        return HttpResponse::Unauthorized().finish();
    }
    // ... rest of implementation
}
```

**Effort:** 2-3 hours
**Priority:** IMMEDIATE

---

### 1.2 Unprotected Access Token After Refresh Token Revocation
**Location:** `cdn/src/auth.rs`
**Issue:** Access tokens remain valid for 15 minutes even after refresh token is revoked.

```rust
pub fn verify_access(token: &str) -> Result<Claims, String> {
    // Only checks JWT signature and expiration
    // Doesn't check if refresh token was revoked!
}
```

**Impact:**
- Compromised tokens stay valid for 15 minutes after logout
- User expects immediate revocation

**Fix:**
```rust
// Option 1: Short-lived access tokens (1-5 minutes)
fn ttl_minutes() -> i64 {
    env::var("ACCESS_TOKEN_TTL_MIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2)  // Changed from 15 to 2 minutes
}

// Option 2: Token revocation check (requires Redis/cache)
pub fn verify_access(token: &str, cache: &Cache) -> Result<Claims, String> {
    let claims = decode_token(token)?;
    // Check blacklist
    if cache.is_token_revoked(&claims.jti).await {
        return Err("Token revoked".to_string());
    }
    Ok(claims)
}
```

**Effort:** 1-2 hours (Option 1) or 4-6 hours (Option 2)
**Priority:** HIGH

---

### 1.3 SQL Injection Risk in Raw Queries
**Location:** Multiple files
**Issue:** While Diesel prevents most SQL injection, there's risk in dynamic queries.

**Current Practice:** ✅ Good - using parameterized queries everywhere

**Recommendation:** Continue using Diesel's query builder. Audit any future raw SQL.

**Priority:** LOW (monitoring only)

---

### 1.4 No CSRF Protection on State-Changing Operations
**Location:** All POST/PATCH/DELETE endpoints
**Issue:** No CSRF tokens on state-changing operations.

```rust
// /upload, /files/{id}, /auth/login all lack CSRF protection
```

**Impact:**
- Malicious websites can trigger file uploads/deletes via logged-in users
- Account takeover possible via crafted requests

**Fix:**
```rust
// Add CSRF middleware
use actix_web_lab::middleware::Csrf;

App::new()
    .wrap(Csrf::new())
    // ... routes
```

**Effort:** 2-4 hours
**Priority:** HIGH

---

### 1.5 Timing Attack on Password Verification
**Location:** `cdn/src/handlers/auth.rs:138`

```rust
if !auth::verify_password(&payload.password, &user.password_hash) {
    return HttpResponse::Unauthorized().body("Invalid credentials");
}
```

**Issue:** Different timing for "user not found" vs "wrong password" reveals valid usernames.

**Fix:**
```rust
// Always verify password even if user doesn't exist
let dummy_hash = "$argon2id$..."; // Pre-generated dummy hash
let user = find_user_by_email(&email).unwrap_or(User {
    password_hash: dummy_hash.to_string(),
    // ... dummy values
});

let is_valid = auth::verify_password(&payload.password, &user.password_hash);

if !is_valid || user.id == 0 {
    return HttpResponse::Unauthorized().body("Invalid credentials");
}
```

**Effort:** 1 hour
**Priority:** MEDIUM

---

### 1.6 No Rate Limiting on File Uploads
**Location:** `cdn/src/main.rs:122`

```rust
web::scope("/upload")
    .wrap(Governor::new(&governor_conf))  // ✅ Good
    .route("", web::post().to(handlers::upload_file))
```

**Issue:** Rate limit is per-request, not per-file-size. Single request can upload multiple huge files.

**Current:** 10 requests/second allowed
**Problem:** Each request can upload 100s of MBs

**Fix:**
```rust
// Add per-user daily upload quota
async fn check_daily_quota(user_id: i32, size: u64, pool: &Pool) -> Result<(), QuotaError> {
    let today_usage = get_user_daily_upload(user_id, pool).await?;
    if today_usage + size > DAILY_LIMIT {
        return Err(QuotaError::ExceededDaily);
    }
    Ok(())
}
```

**Effort:** 4-6 hours
**Priority:** MEDIUM

---

## 🟠 PRIORITY 2: RELIABILITY & DATA INTEGRITY

### 2.1 No Distributed Transactions - Orphaned Files Possible
**Location:** `cdn/src/handlers/files/upload.rs:132-149`

```rust
conn.transaction(|c| {
    let file = diesel::insert_into(files::table)
        .values(&new_file)
        .get_result::<File>(c)?;

    diesel::insert_into(crate::schema::file_locations::table)
        .values(&new_location)
        .execute(c)?;

    Ok(file)
})
```

**Issue:** If storage node upload succeeds but database transaction fails, file is orphaned on storage.

**Scenarios:**
1. Upload to storage → ✅ Success
2. DB insert → ❌ Fails (network/constraint violation)
3. Result: File on disk, no DB record

**Fix:**
```rust
// Two-phase approach
enum UploadState {
    Pending,
    Committed,
}

// Phase 1: Reserve in DB
let reservation = insert_file_reservation(new_file).await?;

// Phase 2: Upload to storage
let upload_result = upload_to_storage(&storage_node, &file_bytes).await;

// Phase 3: Commit or rollback
match upload_result {
    Ok(_) => commit_reservation(reservation.id).await?,
    Err(e) => {
        delete_reservation(reservation.id).await?;
        return Err(e);
    }
}
```

**Effort:** 6-8 hours
**Priority:** HIGH

---

### 2.2 Delete Operation Not Atomic
**Location:** `cdn/src/handlers/files/delete.rs:68-93`

```rust
// Deletes from storage nodes (may fail)
for location in locations {
    client.delete(&url).send().await; // ⚠️ Ignores errors
}

// Then deletes from database
diesel::delete(files::table.find(file_id)).execute(c)
```

**Issue:** If storage delete fails, DB still deletes → file leaked on storage

**Fix:**
```rust
// Track deletion failures
let mut failed_nodes = Vec::new();
for location in &locations {
    if let Err(e) = client.delete(&url).send().await {
        failed_nodes.push(location.id);
    }
}

// Only delete from DB if all storage deletes succeeded
if failed_nodes.is_empty() {
    diesel::delete(files::table.find(file_id)).execute(c)?;
} else {
    return Err(format!("Failed to delete from nodes: {:?}", failed_nodes));
}

// OR: Mark for cleanup
if !failed_nodes.is_empty() {
    mark_for_cleanup(file_id, failed_nodes).await?;
}
```

**Effort:** 3-4 hours
**Priority:** MEDIUM

---

### 2.3 No Storage Node Failure Recovery
**Location:** `cdn/src/handlers/files/download.rs:111-112`

```rust
let location = locations.get(rand::random::<usize>() % locations.len()).unwrap();
let upload_url = format!("{}/chunks/{}", location.storage_node_url, checksum);
```

**Issue:** Picks random node, no retry if it fails.

**Fix:**
```rust
async fn fetch_from_storage_with_retry(
    locations: Vec<FileLocation>,
    checksum: &str,
    max_attempts: usize,
) -> Result<Vec<u8>, String> {
    let mut attempted = HashSet::new();

    for _ in 0..max_attempts {
        // Pick random unattended healthy node
        let location = locations.iter()
            .filter(|loc| !attempted.contains(&loc.id))
            .choose(&mut rand::thread_rng())
            .ok_or("No available nodes")?;

        attempted.insert(location.id);

        let url = format!("{}/chunks/{}", location.storage_node_url, checksum);
        match reqwest::get(&url).await {
            Ok(resp) if resp.status().is_success() => {
                return resp.bytes().await
                    .map(|b| b.to_vec())
                    .map_err(|e| e.to_string());
            }
            _ => continue, // Try next node
        }
    }

    Err("All storage nodes failed".to_string())
}
```

**Effort:** 4-5 hours
**Priority:** HIGH

---

### 2.4 No Connection Pool Exhaustion Handling
**Location:** Multiple files

```rust
let mut conn = match pool.get() {
    Ok(c) => c,
    Err(e) => {
        error!("Could not get DB connection: {}", e);
        return HttpResponse::InternalServerError().finish();
    }
};
```

**Issue:** No graceful degradation when pool exhausted.

**Fix:**
```rust
// Add timeout and circuit breaker
use std::time::Duration;

async fn get_connection_with_timeout(
    pool: &Pool<ConnectionManager<PgConnection>>,
) -> Result<PooledConnection, Error> {
    tokio::time::timeout(
        Duration::from_secs(5),
        pool.get()
    )
    .await
    .map_err(|_| Error::Timeout)?
    .map_err(Error::PoolError)
}

// Circuit breaker pattern
if circuit_breaker.is_open() {
    return HttpResponse::ServiceUnavailable()
        .body("Database temporarily unavailable");
}
```

**Effort:** 3-4 hours
**Priority:** MEDIUM

---

### 2.5 Cache Invalidation Not Triggered on Updates
**Location:** `cdn/src/handlers/files/delete.rs`, `metadata.rs`

**Issue:** Cache populated on read but not invalidated on write operations.

```rust
// In delete_file - no cache invalidation!
diesel::delete(files::table.find(file_id)).execute(c)?;
// ❌ Cache still contains stale data
```

**Fix:**
```rust
pub async fn delete_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    cache: web::Data<FileCache>,  // ← Add cache
    // ...
) -> impl Responder {
    // ... deletion logic ...

    // Invalidate cache
    cache.invalidate_file_completely(file_id, &checksum).await;

    HttpResponse::Ok().finish()
}
```

**Effort:** 2-3 hours
**Priority:** HIGH

---

## 🟡 PRIORITY 3: PERFORMANCE OPTIMIZATIONS

### 3.1 N+1 Query Problem in Short Links
**Location:** `cdn/src/handlers/short_links.rs:350-377`

```rust
let links = short_links::table.load::<ShortLink>(&mut conn)?;

// Then for each link, query variants
let variant_ids: Vec<i32> = links.iter().filter_map(|l| l.variant_id).collect();
let variants = image_variants::table
    .filter(image_variants::id.eq_any(&variant_ids))
    .load(&mut conn)?;
```

**Good!** ✅ Already optimized with batch query.

**Priority:** NONE (already handled)

---

### 3.2 No Database Connection Pooling Configuration
**Location:** `cdn/src/db.rs`

**Issue:** Likely using defaults (10 connections).

**Fix:**
```rust
pub fn establish_connection() -> Pool<ConnectionManager<PgConnection>> {
    let database_url = env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set");

    let manager = ConnectionManager::<PgConnection>::new(database_url);

    Pool::builder()
        .max_size(50)  // Increase from default 10
        .min_idle(Some(10))  // Keep 10 connections warm
        .connection_timeout(Duration::from_secs(10))
        .idle_timeout(Some(Duration::from_secs(300)))
        .build(manager)
        .expect("Failed to create pool")
}
```

**Effort:** 1 hour
**Priority:** MEDIUM

---

### 3.3 Image Processing Blocks Worker
**Location:** `cdn/src/job_processor.rs:73-99`

```rust
async fn process_image(&self, file: File) -> Result<(), String> {
    // CPU-intensive work in async context
    let img = ImageReader::open(&file_path)?  // ⚠️ Blocking I/O
        .decode()?;                             // ⚠️ CPU intensive

    img.resize(width, height, FilterType::Lanczos3);  // ⚠️ CPU intensive
}
```

**Issue:** Blocks tokio worker thread during image processing.

**Fix:**
```rust
async fn process_image(&self, file: File) -> Result<(), String> {
    let file_path = file.filepath.clone();

    // Move to blocking thread pool
    let result = tokio::task::spawn_blocking(move || {
        let img = ImageReader::open(&file_path)?
            .decode()?;

        // Process image...
        img.resize(width, height, FilterType::Lanczos3)
    })
    .await
    .map_err(|e| format!("Task panicked: {}", e))??;

    Ok(result)
}
```

**Effort:** 2-3 hours
**Priority:** MEDIUM

---

### 3.4 No Compression on API Responses
**Location:** `cdn/src/main.rs:113`

```rust
App::new()
    .wrap(Compress::default())  // ✅ Good! Already enabled
```

**Priority:** NONE (already handled)

---

### 3.5 Storage Node Metrics Using Mutex
**Location:** `cdn-storage/src/metrics.rs:27`

```rust
pub type SharedMetrics = Arc<Mutex<Metrics>>;
```

**Issue:** Mutex contention on every request. Use atomics instead.

**Fix:**
```rust
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub struct Metrics {
    pub total_requests: AtomicU64,
    pub total_bytes_stored: AtomicU64,
    pub total_bytes_served: AtomicU64,
    pub put_requests: AtomicU64,
    pub get_requests: AtomicU64,
    pub delete_requests: AtomicU64,
    pub errors: AtomicU64,
}

impl Metrics {
    pub fn increment_requests(&self) {
        self.total_requests.fetch_add(1, Ordering::Relaxed);
    }
}
```

**Effort:** 1-2 hours
**Priority:** LOW

---

## 🟢 PRIORITY 4: CODE QUALITY & MAINTAINABILITY

### 4.1 Unwrap() Usage in Production Code
**Locations:** Multiple files

```rust
// cdn/src/handlers/auth.rs:81
let mut conn2 = pool.get().unwrap();  // ⚠️ Panic on error

// cdn/src/handlers/files/download.rs:111
let location = locations.get(...).unwrap();  // ⚠️ Panic on out of bounds
```

**Impact:** Server crashes on error instead of graceful handling.

**Fix:** Replace all `.unwrap()` with proper error handling:
```rust
let mut conn2 = pool.get()
    .map_err(|e| {
        error!("Failed to get connection: {}", e);
        HttpResponse::InternalServerError().finish()
    })?;
```

**Effort:** 3-4 hours (search and replace ~20 instances)
**Priority:** MEDIUM

---

### 4.2 Unused Imports and Dead Code
**Locations:** Multiple warnings in build output

```rust
warning: unused import: `chrono::Utc`
warning: unused import: `instrument`
warning: unused variable: `config`
warning: fields `filename`, `filepath`, and `file_size` are never read
```

**Fix:**
```bash
cargo fix --allow-dirty --allow-staged
cargo clippy --fix
```

**Effort:** 30 minutes
**Priority:** LOW

---

### 4.3 No Structured Logging Context
**Location:** All handlers

```rust
info!("Processing image: {} (ID: {})", file.filename, file.id);
```

**Better:**
```rust
info!(
    file_id = file.id,
    filename = %file.filename,
    checksum = %file.checksum,
    "Processing image"
);
```

**Benefit:** Better searchability in log aggregation systems.

**Effort:** 2-3 hours
**Priority:** LOW

---

### 4.4 Missing Error Types
**Location:** All error handling

**Current:** Using `String` for errors everywhere
**Better:** Custom error types with `thiserror`

```rust
use thiserror::Error;

#[derive(Error, Debug)]
pub enum CdnError {
    #[error("Database error: {0}")]
    Database(#[from] diesel::result::Error),

    #[error("Storage node unreachable: {0}")]
    StorageNode(String),

    #[error("File not found: {0}")]
    NotFound(String),

    #[error("Authentication failed")]
    Unauthorized,
}
```

**Effort:** 4-6 hours
**Priority:** LOW

---

### 4.5 No Integration Tests
**Location:** Missing `tests/` directory

**Current:** Only unit tests in `cache.rs`
**Need:** Integration tests for:
- Full upload/download cycle
- Multi-node failover
- Authentication flows
- Cache invalidation

**Effort:** 8-12 hours
**Priority:** MEDIUM

---

### 4.6 No Health Check Dependencies
**Location:** `cdn/src/main.rs` (missing endpoint)

**Issue:** No `/health` endpoint for load balancers.

**Fix:**
```rust
async fn health_check(pool: web::Data<Pool>) -> impl Responder {
    // Check database
    let db_ok = pool.get().is_ok();

    // Check storage nodes
    let storage_ok = check_storage_health().await;

    if db_ok && storage_ok {
        HttpResponse::Ok().json(json!({
            "status": "healthy",
            "database": "ok",
            "storage": "ok"
        }))
    } else {
        HttpResponse::ServiceUnavailable().json(json!({
            "status": "unhealthy",
            "database": if db_ok { "ok" } else { "error" },
            "storage": if storage_ok { "ok" } else { "error" }
        }))
    }
}
```

**Effort:** 2-3 hours
**Priority:** HIGH

---

## 📊 PRIORITY 5: MONITORING & OBSERVABILITY

### 5.1 No Distributed Tracing
**Current:** Basic logging with tracing crate
**Missing:** Request IDs across services

**Fix:**
```rust
use actix_web_opentelemetry::RequestTracing;
use opentelemetry::global;

App::new()
    .wrap(RequestTracing::new())
    // Propagates trace context to storage nodes
```

**Effort:** 4-6 hours
**Priority:** LOW

---

### 5.2 No Alerting Metrics
**Current:** Prometheus metrics exposed
**Missing:** Error rate, latency percentiles, SLO tracking

**Fix:**
```rust
// Add custom metrics
use prometheus::{IntCounter, Histogram};

lazy_static! {
    static ref UPLOAD_FAILURES: IntCounter = register_int_counter!(
        "cdn_upload_failures_total",
        "Total failed uploads"
    ).unwrap();

    static ref DOWNLOAD_LATENCY: Histogram = register_histogram!(
        "cdn_download_duration_seconds",
        "Download latency"
    ).unwrap();
}
```

**Effort:** 3-4 hours
**Priority:** MEDIUM

---

### 5.3 No Request Correlation IDs
**Issue:** Can't trace requests across CDN → Storage Node calls.

**Fix:**
```rust
use uuid::Uuid;

async fn upload_file(req: HttpRequest, ...) {
    let request_id = req
        .headers()
        .get("X-Request-ID")
        .and_then(|h| h.to_str().ok())
        .map(String::from)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    info!(request_id = %request_id, "Starting upload");

    // Forward to storage node
    client.put(&url)
        .header("X-Request-ID", request_id)
        .send()
        .await?;
}
```

**Effort:** 2-3 hours
**Priority:** MEDIUM

---

## 🔧 PRIORITY 6: INFRASTRUCTURE IMPROVEMENTS

### 6.1 No TLS/Encryption Between Services
**Location:** All HTTP calls between CDN and storage nodes

```rust
let upload_url = format!("{}/chunks/{}", storage_node, checksum);
// ⚠️ HTTP only, no TLS
```

**Impact:** Man-in-the-middle attacks on internal network.

**Fix:**
- Use HTTPS URLs for storage nodes
- Add mutual TLS (mTLS) for service authentication
- Rotate certificates automatically

**Effort:** 6-8 hours
**Priority:** HIGH (especially for production)

---

### 6.2 Single Origin Server (SPOF)
**Architecture Issue:** Only one origin server.

**Fix:**
- Deploy multiple origin servers behind load balancer
- Share cache via Redis
- Use distributed locks for coordination

**Effort:** 16-20 hours
**Priority:** HIGH (production requirement)

---

### 6.3 No Database Read Replicas
**Current:** All queries go to primary database.

**Fix:**
```rust
// Read-only queries use replica
let read_pool = establish_read_replica_connection();

// Writes use primary
let write_pool = establish_connection();
```

**Effort:** 4-6 hours
**Priority:** LOW (optimize later)

---

### 6.4 No Configuration Management
**Current:** Environment variables only
**Missing:** Configuration reload without restart

**Fix:**
- Use `config` crate for layered configuration
- Support config files + env vars + runtime updates
- Add `/admin/config/reload` endpoint

**Effort:** 4-6 hours
**Priority:** LOW

---

## 📋 SUMMARY TABLE

| Priority | Issue | Impact | Effort | Category |
|----------|-------|--------|--------|----------|
| **P1** | No auth on storage nodes | Critical | 2-3h | Security |
| **P1** | Access token after revocation | High | 1-2h | Security |
| **P1** | No CSRF protection | High | 2-4h | Security |
| **P2** | No distributed transactions | High | 6-8h | Reliability |
| **P2** | No storage failover | High | 4-5h | Reliability |
| **P2** | Cache not invalidated | High | 2-3h | Reliability |
| **P3** | Image processing blocks | Medium | 2-3h | Performance |
| **P3** | No connection pool config | Medium | 1h | Performance |
| **P4** | Unwrap() in prod code | Medium | 3-4h | Code Quality |
| **P4** | No integration tests | Medium | 8-12h | Code Quality |
| **P5** | No health check | High | 2-3h | Observability |
| **P5** | No request correlation | Medium | 2-3h | Observability |
| **P6** | No TLS between services | High | 6-8h | Infrastructure |
| **P6** | Single origin server | High | 16-20h | Infrastructure |

---

## 🎯 RECOMMENDED ACTION PLAN

### Week 1: Critical Security (16-20 hours)
1. Add authentication to storage nodes (P1.1)
2. Reduce access token TTL (P1.2)
3. Add CSRF protection (P1.4)
4. Fix timing attack (P1.5)
5. Add health check endpoint (P5.1)

### Week 2: Reliability (12-16 hours)
1. Implement distributed transactions (P2.1)
2. Add storage node failover (P2.3)
3. Fix cache invalidation (P2.5)
4. Fix atomic delete (P2.2)

### Week 3: Performance & Production Readiness (10-14 hours)
1. Fix image processing blocking (P3.3)
2. Configure connection pool (P3.2)
3. Add request correlation IDs (P5.3)
4. Remove unwrap() calls (P4.1)

### Week 4: Infrastructure (16-20 hours)
1. Add TLS between services (P6.1)
2. Multi-origin setup (P6.2)
3. Add monitoring metrics (P5.2)

---

## ✅ THINGS DONE WELL

1. **Excellent caching implementation** - Comprehensive metrics, invalidation events
2. **Good password security** - Argon2 with pepper and salt
3. **Token rotation** - Refresh tokens properly rotated
4. **Health monitoring** - Automatic storage node health checks
5. **Deduplication** - SHA256-based content deduplication
6. **Rate limiting** - Proper rate limiting on auth and uploads
7. **Async job processing** - Non-blocking image processing queue
8. **Structured architecture** - Clean separation of concerns

---

## 📚 REFERENCES

- [OWASP Top 10](https://owasp.org/www-project-top-ten/)
- [Rust Security Guidelines](https://anssi-fr.github.io/rust-guide/)
- [Distributed Systems Patterns](https://martinfowler.com/articles/patterns-of-distributed-systems/)
- [Actix Web Best Practices](https://actix.rs/docs/middleware/)

---

**Next Steps:**
1. Review this document with the team
2. Prioritize based on deployment timeline
3. Create tickets in issue tracker
4. Assign owners for each priority area
