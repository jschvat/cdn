# Unwrap() Audit Report

**Purpose:** Identify all `.unwrap()` calls that could cause panics in production
**Date:** 2025-11-12
**Total Found:** 15 instances
**Critical:** 7 instances
**Medium Risk:** 2 instances
**Low Risk/OK:** 6 instances

---

## 🔴 CRITICAL - Will Crash in Production (7)

### 1. Auth Handler - Database Connection Pool (3 instances)
**Severity:** 🔴 **CRITICAL**

**Locations:**
- `src/handlers/auth.rs:81`
- `src/handlers/auth.rs:161`
- `src/handlers/auth.rs:205`

**Code:**
```rust
// Line 81 - register()
let mut conn2 = pool.get().unwrap();
let _ = web::block(move || {
    diesel::insert_into(crate::schema::refresh_tokens::table)
        .values(NewRefreshToken { ... })
        .execute(&mut conn2)
}).await;

// Line 161 - login()
let mut conn2 = pool.get().unwrap();
// ... same pattern

// Line 205 - refresh_token()
let mut conn2 = pool.get().unwrap();
// ... same pattern
```

**Problem:**
- Will **panic and crash server** if connection pool exhausted
- Happens during high load when all 50 connections are in use
- User gets 500 error, but server crashes instead of graceful error

**Impact:** User loses session data, server crashes, no logging

**Fix:**
```rust
let mut conn2 = match pool.get() {
    Ok(c) => c,
    Err(e) => {
        error!("Failed to get DB connection for refresh token: {}", e);
        return HttpResponse::InternalServerError()
            .body("Database temporarily unavailable");
    }
};

let result = web::block(move || {
    diesel::insert_into(crate::schema::refresh_tokens::table)
        .values(NewRefreshToken { ... })
        .execute(&mut conn2)
}).await;

match result {
    Ok(Ok(_)) => { /* success */ },
    Ok(Err(e)) => {
        error!("Failed to insert refresh token: {}", e);
        return HttpResponse::InternalServerError()
            .body("Failed to create session");
    }
    Err(e) => {
        error!("Blocking error: {}", e);
        return HttpResponse::InternalServerError()
            .body("Internal server error");
    }
}
```

---

### 2. Download Handler - Array Index Out of Bounds (2 instances)
**Severity:** 🔴 **CRITICAL**

**Locations:**
- `src/handlers/files/download.rs:291`
- `src/handlers/files/download.rs:329`

**Code:**
```rust
// Line 291 - Fallback to random selection
let location = locs.get(rand::random::<usize>() % locs.len()).unwrap();

// Line 329 - Random selection from available nodes
let location = available_locs.get(rand::random::<usize>() % available_locs.len()).unwrap();
```

**Problem:**
- If `locs` is empty, `% locs.len()` = division by zero → **PANIC**
- If `locs` length changes between check and access → race condition → **PANIC**
- Server crashes when trying to download file

**Impact:** Complete service outage for downloads

**Fix:**
```rust
// Line 291
let location = match locs.get(rand::random::<usize>() % locs.len().max(1)) {
    Some(loc) => loc,
    None => {
        error!("No storage locations available for redirect");
        return HttpResponse::NotFound()
            .body("No storage nodes available");
    }
};

// OR better - we already checked !locs.is_empty(), so this is safe:
// But add defensive check:
if locs.is_empty() {
    error!("Unexpected empty locations list");
    return HttpResponse::NotFound().body("No storage nodes available");
}
let location = &locs[rand::random::<usize>() % locs.len()];

// Line 329 - Same pattern
if available_locs.is_empty() {
    error!("No available storage locations for redirect");
    return HttpResponse::NotFound().body("No storage nodes available");
}
let location = available_locs[rand::random::<usize>() % available_locs.len()];
```

---

### 3. Short Links - Array Index Out of Bounds
**Severity:** 🔴 **CRITICAL**

**Location:** `src/handlers/short_links.rs:289`

**Code:**
```rust
match locations {
    Ok(locs) if !locs.is_empty() => {
        let location = locs.get(rand::random::<usize>() % locs.len()).unwrap();
        let storage_url = format!("{}/chunks/{}", location.storage_node_url, file.checksum);
        // ...
    }
}
```

**Problem:**
- Same as above - will panic if locs becomes empty
- Division by zero if length is 0

**Impact:** Short link resolution fails, server crashes

**Fix:**
```rust
match locations {
    Ok(locs) if !locs.is_empty() => {
        // We already checked !is_empty(), but be defensive
        let idx = rand::random::<usize>() % locs.len();
        let location = &locs[idx]; // Use indexing instead of .get().unwrap()
        let storage_url = format!("{}/chunks/{}", location.storage_node_url, file.checksum);
        // ...
    }
}
```

---

### 4. Upload Handler - Missing Content-Disposition Header
**Severity:** 🔴 **CRITICAL**

**Location:** `src/handlers/files/upload.rs:46`

**Code:**
```rust
while let Some(Ok(mut field)) = payload.next().await {
    let content_disposition = field.content_disposition().cloned().unwrap();
    let filename = content_disposition.get_filename()
        .map(sanitize_filename)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    // ...
}
```

**Problem:**
- Will **panic** if multipart field doesn't have Content-Disposition header
- Malformed requests or certain clients may not send this header
- Server crashes during upload

**Impact:** Upload endpoint unusable, server crashes

**Fix:**
```rust
while let Some(Ok(mut field)) = payload.next().await {
    let content_disposition = match field.content_disposition() {
        Some(cd) => cd.clone(),
        None => {
            warn!("Multipart field missing Content-Disposition header, skipping");
            continue; // Skip this field
        }
    };

    let filename = content_disposition.get_filename()
        .map(sanitize_filename)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    // ...
}
```

---

## 🟡 MEDIUM RISK - Could Crash But Less Likely (2)

### 5. Notification Service - Mutex Poisoning
**Severity:** 🟡 **MEDIUM**

**Locations:**
- `src/notification.rs:27`
- `src/notification.rs:33`

**Code:**
```rust
// Line 27
pub fn subscribe(&self, url: String) {
    let mut subscribers = self.subscribers.lock().unwrap();
    subscribers.push(url);
}

// Line 33
pub async fn publish(&self, event: Event) {
    let subscribers = self.subscribers.lock().unwrap().clone();
    // ...
}
```

**Problem:**
- Will panic if mutex becomes **poisoned** (another thread panicked while holding lock)
- Unlikely but possible if other code panics

**Impact:** Notification system fails, server crashes

**Fix:**
```rust
pub fn subscribe(&self, url: String) {
    let mut subscribers = match self.subscribers.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            error!("Mutex poisoned, recovering");
            poisoned.into_inner() // Recover from poisoned mutex
        }
    };
    subscribers.push(url);
}

pub async fn publish(&self, event: Event) {
    let subscribers = match self.subscribers.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => {
            error!("Mutex poisoned during publish, recovering");
            poisoned.into_inner().clone()
        }
    };
    // ...
}
```

---

### 6. Edge Handler - Missing Admin Token
**Severity:** 🟡 **MEDIUM** (Module currently disabled)

**Location:** `src/handlers/edge.rs:156`

**Code:**
```rust
let admin_token = config.admin_token.as_ref().unwrap();
```

**Problem:**
- Will panic if `ADMIN_TOKEN` environment variable not set
- Only affects edge functionality (currently disabled)

**Impact:** Edge server features crash

**Fix:**
```rust
let admin_token = match config.admin_token.as_ref() {
    Some(token) => token,
    None => {
        error!("ADMIN_TOKEN not configured");
        return HttpResponse::InternalServerError()
            .body("Server misconfigured: admin token missing");
    }
};
```

---

## 🟢 LOW RISK / OK (6)

### 7. Cache Tests - Serialization
**Severity:** 🟢 **OK - Test Code**

**Locations:**
- `src/cache.rs:639` - Test code
- `src/cache.rs:640` - Test code
- `src/cache.rs:651` - Test code
- `src/cache.rs:652` - Test code

**Code:**
```rust
#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn test_invalidation_event_serialization() {
        let event = CacheInvalidationEvent::InvalidateFile { file_id: 42 };
        let json = serde_json::to_string(&event).unwrap(); // OK in tests
        let deserialized: CacheInvalidationEvent = serde_json::from_str(&json).unwrap();
        // ...
    }
}
```

**Status:** ✅ **OK** - Test code is allowed to panic
**Action:** None needed

---

### 8. Edge Manager - Geo Distance
**Severity:** 🟢 **LOW - Module Disabled**

**Locations:**
- `src/edge_manager.rs:186`
- `src/edge_manager.rs:187`

**Code:**
```rust
.min_by(|a, b| {
    let dist_a = a.geo_location.as_ref().unwrap().distance_to(location);
    let dist_b = b.geo_location.as_ref().unwrap().distance_to(location);
    // ...
});
```

**Status:** ⚠️ Module temporarily disabled
**Action:** Fix when re-enabling edge module

**Fix:**
```rust
.min_by(|a, b| {
    let dist_a = match a.geo_location.as_ref() {
        Some(loc) => loc.distance_to(location),
        None => f64::MAX, // Treat as far away if no location
    };
    let dist_b = match b.geo_location.as_ref() {
        Some(loc) => loc.distance_to(location),
        None => f64::MAX,
    };
    // ...
});
```

---

## 📊 Summary Table

| File | Line | Severity | Issue | Fix Time |
|------|------|----------|-------|----------|
| `auth.rs` | 81 | 🔴 Critical | Pool exhaustion crash | 10 min |
| `auth.rs` | 161 | 🔴 Critical | Pool exhaustion crash | 10 min |
| `auth.rs` | 205 | 🔴 Critical | Pool exhaustion crash | 10 min |
| `download.rs` | 291 | 🔴 Critical | Array out of bounds | 5 min |
| `download.rs` | 329 | 🔴 Critical | Array out of bounds | 5 min |
| `short_links.rs` | 289 | 🔴 Critical | Array out of bounds | 5 min |
| `upload.rs` | 46 | 🔴 Critical | Missing header crash | 5 min |
| `notification.rs` | 27 | 🟡 Medium | Mutex poisoning | 5 min |
| `notification.rs` | 33 | 🟡 Medium | Mutex poisoning | 5 min |
| `edge.rs` | 156 | 🟡 Medium | Missing config | 5 min |
| `cache.rs` | 639-652 | 🟢 OK | Test code | - |
| `edge_manager.rs` | 186-187 | 🟢 Low | Disabled module | 5 min |

**Total Critical:** 7 instances (~1 hour to fix)
**Total Medium:** 3 instances (~15 min to fix)
**Total Low/OK:** 5 instances (defer or skip)

**Grand Total Fix Time:** ~1.5 hours

---

## 🎯 Recommended Fix Order

### Priority 1: Auth Handlers (30 min)
Fix all 3 pool.get().unwrap() in auth.rs - these are most likely to occur under load

### Priority 2: Array Access (15 min)
Fix all array indexing unwraps in download.rs and short_links.rs

### Priority 3: Upload Handler (5 min)
Fix content_disposition unwrap

### Priority 4: Notification Mutex (10 min)
Fix mutex lock unwraps with poison recovery

### Optional: Edge Module (when re-enabled)
Fix edge_manager.rs and edge.rs unwraps

---

## 🔧 Fix Template

**Before:**
```rust
let conn = pool.get().unwrap();
```

**After:**
```rust
let conn = match pool.get() {
    Ok(c) => c,
    Err(e) => {
        error!("Database connection pool exhausted: {}", e);
        return HttpResponse::ServiceUnavailable()
            .body("Service temporarily unavailable");
    }
};
```

---

## 📋 Testing Strategy

After fixing unwraps:

1. **Compile Test**
   ```bash
   cargo build
   # Should succeed with no new errors
   ```

2. **Unit Tests**
   ```bash
   cargo test
   # All existing tests should still pass
   ```

3. **Stress Testing**
   ```bash
   # Exhaust connection pool
   ab -n 10000 -c 100 http://localhost:8080/auth/login

   # Should return 503, not crash
   ```

4. **Malformed Request Testing**
   ```bash
   # Upload without Content-Disposition
   curl -X POST http://localhost:8080/upload \
     -H "Content-Type: multipart/form-data" \
     --data-binary @/dev/null

   # Should return error, not crash
   ```

---

## ✅ Acceptance Criteria

After fixes:
- [ ] All cargo build succeeds
- [ ] All tests pass
- [ ] Server handles connection pool exhaustion gracefully (503, not panic)
- [ ] Server handles empty storage location lists gracefully
- [ ] Server handles malformed uploads gracefully
- [ ] No unwrap() calls in critical request paths
- [ ] Proper error messages in logs

---

## 📝 Notes

**Why unwrap() is dangerous:**
- Causes **immediate panic** and server crash
- No error logging
- No graceful degradation
- Loses all in-flight requests
- Breaks HTTP connection abruptly

**Better alternatives:**
- `match` with explicit error handling
- `unwrap_or()` / `unwrap_or_else()` with defaults
- `?` operator to propagate errors
- `map_err()` to transform errors

**When unwrap() is OK:**
- Test code (`#[cfg(test)]`)
- Initialization code that must succeed
- Static/compile-time values
- After explicit checks that guarantee Some/Ok

---

**Generated:** 2025-11-12
**Status:** Ready for implementation
**Estimated Fix Time:** 1-1.5 hours for all critical issues
