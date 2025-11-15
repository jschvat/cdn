# Quick Reference: Top 10 Critical Issues

## 🚨 FIX IMMEDIATELY (Before Production)

### 1. Storage Node Authentication (30 min)
**File:** `cdn-storage/src/handlers/storage.rs`
**Problem:** No auth on PUT/DELETE - anyone can upload/delete files
**Fix:**
```rust
// Add to put_chunk, get_chunk, delete_chunk:
if !verify_admin_token(&req, &config.admin_token) {
    return HttpResponse::Unauthorized().finish();
}
```

### 2. Cache Invalidation on Delete (15 min)
**File:** `cdn/src/handlers/files/delete.rs:93`
**Problem:** Deleted files still served from cache
**Fix:**
```rust
// After line 93, add:
cache.invalidate_file_completely(file_id, &checksum).await;
```

### 3. Cache Invalidation on Update (15 min)
**File:** `cdn/src/handlers/files/metadata.rs`
**Problem:** Updated metadata not reflected in cache
**Fix:**
```rust
// After successful update:
cache.invalidate_file(file_id).await;
```

## ⚠️ FIX THIS WEEK

### 4. Reduce Access Token Lifetime (5 min)
**File:** `cdn/src/auth.rs:97`
**Problem:** 15 min window after logout where token still valid
**Fix:**
```rust
fn ttl_minutes() -> i64 {
    env::var("ACCESS_TOKEN_TTL_MIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2)  // Changed from 15 to 2
}
```

### 5. Add Health Check Endpoint (1 hour)
**File:** `cdn/src/main.rs`
**Problem:** Load balancers can't check if service is healthy
**Fix:**
```rust
// Add route:
.service(web::resource("/health").route(web::get().to(handlers::health_check)))

// In handlers/mod.rs:
pub async fn health_check(pool: web::Data<Pool>) -> impl Responder {
    match pool.get() {
        Ok(_) => HttpResponse::Ok().json(json!({"status": "healthy"})),
        Err(_) => HttpResponse::ServiceUnavailable()
            .json(json!({"status": "unhealthy"}))
    }
}
```

### 6. Storage Failover (2 hours)
**File:** `cdn/src/handlers/files/download.rs:111`
**Problem:** Random node selection, no retry on failure
**Fix:**
```rust
// Try multiple nodes until success
for location in &locations {
    let url = format!("{}/chunks/{}", location.storage_node_url, checksum);
    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => {
            return HttpResponse::Found()
                .append_header(("Location", url))
                .finish();
        }
        _ => continue, // Try next node
    }
}
HttpResponse::NotFound().body("File unavailable on all nodes")
```

### 7. Fix Image Processing Blocking (1 hour)
**File:** `cdn/src/job_processor.rs:100`
**Problem:** CPU-intensive work blocks async runtime
**Fix:**
```rust
let result = tokio::task::spawn_blocking(move || {
    // Image processing here
    let img = ImageReader::open(&file_path)?.decode()?;
    // ... resize operations ...
    Ok(img)
}).await??;
```

### 8. Add CSRF Protection (1 hour)
**File:** `cdn/src/main.rs`
**Problem:** State-changing operations vulnerable to CSRF
**Fix:**
```toml
# Cargo.toml
actix-web-lab = "0.20"
```
```rust
use actix_web_lab::middleware::{Csrf, CsrfFilter};

App::new()
    .wrap(Csrf::new().filter(CsrfFilter::MethodBased))
```

### 9. Remove Unwrap Calls (2 hours)
**Files:** Multiple
**Problem:** Server panics instead of returning errors
**Find all:**
```bash
rg "\.unwrap\(\)" --type rust cdn/src/
```
**Replace with:**
```rust
// Instead of:
let conn = pool.get().unwrap();

// Use:
let conn = pool.get().map_err(|e| {
    error!("Pool error: {}", e);
    HttpResponse::InternalServerError().finish()
})?;
```

### 10. Configure Connection Pool (5 min)
**File:** `cdn/src/db.rs`
**Problem:** Default 10 connections may be too low
**Fix:**
```rust
Pool::builder()
    .max_size(50)
    .min_idle(Some(10))
    .connection_timeout(Duration::from_secs(10))
    .build(manager)
    .expect("Failed to create pool")
```

---

## 📊 Impact Summary

| Fix | Security | Reliability | Performance | Time |
|-----|----------|-------------|-------------|------|
| #1 Storage Auth | ⚠️ CRITICAL | - | - | 30m |
| #2 Cache Delete | - | HIGH | HIGH | 15m |
| #3 Cache Update | - | HIGH | HIGH | 15m |
| #4 Token TTL | HIGH | - | - | 5m |
| #5 Health Check | - | HIGH | - | 1h |
| #6 Failover | - | HIGH | - | 2h |
| #7 Image Blocking | - | - | HIGH | 1h |
| #8 CSRF | HIGH | - | - | 1h |
| #9 Remove Unwraps | MEDIUM | HIGH | - | 2h |
| #10 Pool Config | - | MEDIUM | MEDIUM | 5m |

**Total Time: ~8.5 hours**

---

## 🎯 Suggested Order

**Today (1 hour):**
1. Storage auth (#1) - 30 min
2. Cache invalidation (#2, #3) - 30 min

**This Week (7.5 hours):**
3. Token TTL + Health check + Pool config (#4, #5, #10) - 1.25 hours
4. Failover + Image blocking (#6, #7) - 3 hours
5. CSRF + Remove unwraps (#8, #9) - 3 hours
6. Test everything - 30 min

---

## ✅ Verification Checklist

After fixes:
- [ ] Run `cargo test` - all tests pass
- [ ] Run `cargo clippy` - no warnings
- [ ] Try uploading file without auth token → 401
- [ ] Delete file, verify cache returns 404
- [ ] Update file metadata, verify cache reflects changes
- [ ] Restart service, check health endpoint returns 200
- [ ] Simulate storage node failure, verify failover works
- [ ] Upload large image, verify server stays responsive
- [ ] Check logs for any panic/unwrap traces

---

## 📞 Need Help?

- Security questions: Review OWASP guidelines
- Performance tuning: Use `cargo flamegraph`
- Database issues: Check Diesel documentation
- Deployment: Refer to infrastructure team
