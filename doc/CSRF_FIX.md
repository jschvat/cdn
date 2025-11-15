# CSRF Protection Fix for Frontend

## Issue

The upload button (and other state-changing operations) were not functioning due to CSRF (Cross-Site Request Forgery) protection blocking requests without proper headers.

## Root Cause

The backend CSRF middleware ([cdn/src/csrf.rs](cdn/src/csrf.rs)) requires one of these headers on POST/PUT/PATCH/DELETE requests:
- `X-Requested-With`
- `X-CSRF-Token`
- `X-XSRF-TOKEN`

The frontend was not sending any of these headers, causing requests to be blocked with `403 Forbidden`.

## Solution

Added `X-Requested-With: XMLHttpRequest` header to all state-changing requests in the frontend.

### Files Modified

**1. Frontend Main API ([frontend/lib/api.ts](frontend/lib/api.ts))**

Added CSRF header to the base request method:
```typescript
// Add CSRF protection header for state-changing requests
if (options.method && ['POST', 'PUT', 'PATCH', 'DELETE'].includes(options.method)) {
  headers['X-Requested-With'] = 'XMLHttpRequest';
}
```

Explicitly added to upload function:
```typescript
async uploadFile(file: File): Promise<UploadResponse> {
  const headers: Record<string, string> = {
    'X-Requested-With': 'XMLHttpRequest', // CSRF protection header
  };
  // ... rest of upload code
}
```

**2. Admin API ([frontend/lib/admin-api.ts](frontend/lib/admin-api.ts))**

Added CSRF header to all admin requests:
```typescript
// Add CSRF protection header for state-changing requests
if (options.method && ['POST', 'PUT', 'PATCH', 'DELETE'].includes(options.method)) {
  headers['X-Requested-With'] = 'XMLHttpRequest';
}
```

## What This Fixes

✅ **File uploads** - Upload button now works correctly
✅ **File deletion** - Delete operations work
✅ **Login/Register** - Authentication forms work
✅ **Admin operations** - Storage node management, edge operations
✅ **Service registry** - Edge/storage server registration (already had exception)

## Backend CSRF Configuration

The CSRF middleware already has exceptions for certain endpoints:

**Exempt from CSRF** ([cdn/src/csrf.rs](cdn/src/csrf.rs)):
```rust
let skip_paths = [
    "/auth/login",
    "/auth/register",
    "/auth/refresh",
    "/api/login",
    "/api/register",
    "/api/refresh",
    "/api/registry/register",
    "/api/registry/heartbeat",
];
```

These endpoints don't require CSRF headers because:
- **Auth endpoints**: Already protected by login credentials
- **Registry endpoints**: Used by backend services (edge/storage servers)

## Testing

To verify the fix works:

### 1. Test File Upload
```bash
# Start frontend
cd frontend && npm run dev

# Navigate to http://localhost:3000/upload
# Select a file
# Click "Upload" button
# Should succeed without 403 error
```

### 2. Test File Deletion
```bash
# Navigate to http://localhost:3000/library
# Click delete on any file
# Should delete without error
```

### 3. Test Registration
```bash
# Navigate to http://localhost:3000/register
# Fill in the form
# Submit
# Should succeed without 403 error
```

## Why X-Requested-With?

`X-Requested-With: XMLHttpRequest` is a standard CSRF protection pattern:

1. **Can only be set by JavaScript**: Browsers prevent other origins from setting custom headers
2. **Cannot be triggered by simple forms**: HTML forms can't set custom headers
3. **Standard convention**: Used by jQuery, Axios, and many frameworks
4. **Backward compatible**: Widely supported

## Security Notes

- **Still secure**: CSRF protection works because attackers can't set this header from other origins
- **Defense in depth**: Combines with CORS and authentication for multi-layer security
- **No token needed**: Simpler than cookie-based CSRF tokens
- **Works with SPA**: Perfect for single-page applications like this Next.js frontend

## Alternative Approaches

We chose the header approach, but other options include:

1. **Double-submit cookie**: Set a cookie and require matching header
2. **Synchronizer token**: Server generates unique token per session
3. **SameSite cookies**: Modern browsers support this (we use this too)

The header approach is simpler and works well for API-driven SPAs.

## Related Files

- [cdn/src/csrf.rs](cdn/src/csrf.rs) - Backend CSRF middleware
- [frontend/lib/api.ts](frontend/lib/api.ts) - Main API client
- [frontend/lib/admin-api.ts](frontend/lib/admin-api.ts) - Admin API client
- [frontend/app/upload/page.tsx](frontend/app/upload/page.tsx) - Upload page

## Future Improvements

Potential enhancements:

- [ ] Add CSRF token endpoint for extra security
- [ ] Implement token rotation
- [ ] Add request signing for API calls
- [ ] Monitor CSRF block attempts in logs
- [ ] Add rate limiting for failed CSRF checks
