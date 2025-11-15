# Security Overview

This document provides a comprehensive overview of the security features implemented in the CDN system.

## Security Improvements Implemented

All **Priority 1 Critical Security Issues** have been resolved:

### ✅ 1. CSRF Protection
- **Status**: Implemented
- **Location**: [cdn/src/csrf.rs](cdn/src/csrf.rs)
- **Protection Method**: Custom header validation

### ✅ 2. TLS/HTTPS for Storage Communication
- **Status**: Implemented
- **Location**: [cdn-storage/src/tls.rs](cdn-storage/src/tls.rs), [cdn/src/http_client.rs](cdn/src/http_client.rs)
- **Encryption**: TLS 1.2/1.3 with Rustls

### ✅ 3. Request Signing for Storage Operations
- **Status**: Implemented
- **Location**: [cdn/src/request_signing.rs](cdn/src/request_signing.rs), [cdn-storage/src/signing.rs](cdn-storage/src/signing.rs)
- **Signing Method**: HMAC-SHA256

### ✅ 4. Token Blacklist/Revocation
- **Status**: Implemented
- **Location**: [cdn/src/auth.rs](cdn/src/auth.rs)
- **Storage**: Database with JTI tracking

---

## 1. CSRF Protection

### Implementation

**Middleware**: [cdn/src/csrf.rs](cdn/src/csrf.rs)

The system uses custom header-based CSRF protection:

```rust
// Requires one of these headers on state-changing requests:
- X-Requested-With: XMLHttpRequest
- X-CSRF-Token: <token>
- X-XSRF-TOKEN: <token>
```

### Protected Methods
- POST
- PUT
- PATCH
- DELETE

### Exempt Endpoints
- `/auth/login`
- `/auth/register`
- `/auth/refresh`

### Frontend Integration

The frontend automatically adds the required header:

```typescript
// In authorizedFetch() - frontend/src/App.tsx:226-258
if (["POST", "PUT", "PATCH", "DELETE"].includes(method)) {
  headers.set("X-Requested-With", "XMLHttpRequest");
}
```

### Why This Works

Modern browsers automatically include this header for legitimate requests made via `XMLHttpRequest` or `fetch()`, but attackers cannot set custom headers in cross-origin requests due to CORS restrictions.

### Testing

```bash
# Valid request (will succeed)
curl -X POST http://localhost:8080/files/123 \
  -H "Authorization: Bearer $TOKEN" \
  -H "X-Requested-With: XMLHttpRequest"

# Invalid request (will fail with 403)
curl -X POST http://localhost:8080/files/123 \
  -H "Authorization: Bearer $TOKEN"
```

---

## 2. TLS/HTTPS for Storage Communication

### Implementation

**Storage Node TLS**: [cdn-storage/src/tls.rs](cdn-storage/src/tls.rs)
**CDN HTTP Client**: [cdn/src/http_client.rs](cdn/src/http_client.rs)

All communication between the CDN origin and storage nodes is encrypted using TLS.

### Configuration

#### Development (Self-Signed Certificates)

Generate certificates:
```bash
cd cdn-storage
./generate-certs.sh
```

Storage node `.env`:
```env
USE_TLS=true
TLS_CERT_PATH=./certs/cert.pem
TLS_KEY_PATH=./certs/key.pem
```

CDN `.env`:
```env
STORAGE_NODES=https://localhost:8083
ACCEPT_INVALID_TLS_CERTS=true  # Development only!
```

#### Production (CA-Signed Certificates)

Storage node `.env`:
```env
USE_TLS=true
TLS_CERT_PATH=/etc/letsencrypt/live/storage1.example.com/fullchain.pem
TLS_KEY_PATH=/etc/letsencrypt/live/storage1.example.com/privkey.pem
```

CDN `.env`:
```env
STORAGE_NODES=https://storage1.example.com
ACCEPT_INVALID_TLS_CERTS=false  # MUST be false in production
```

### TLS Stack

- **Library**: Rustls 0.21 (memory-safe, modern TLS)
- **Protocols**: TLS 1.2, TLS 1.3
- **Cipher Suites**: Secure defaults (no weak ciphers)
- **Certificate Validation**: Full chain validation in production

### Certificate Management

**Let's Encrypt** (recommended for production):
```bash
# Generate certificates
sudo certbot certonly --standalone -d storage1.example.com

# Auto-renewal
0 0 * * 0 certbot renew --quiet --deploy-hook "systemctl restart cdn-storage"
```

See [cdn-storage/TLS_SETUP.md](cdn-storage/TLS_SETUP.md) for detailed instructions.

---

## 3. Request Signing for Storage Operations

### Implementation

**CDN Signing**: [cdn/src/request_signing.rs](cdn/src/request_signing.rs)
**Storage Verification**: [cdn-storage/src/signing.rs](cdn-storage/src/signing.rs)

All requests to storage nodes are signed with HMAC-SHA256 to prevent unauthorized access.

### How It Works

#### Request Signing (CDN Origin)

```rust
// 1. Generate signature
let timestamp = Utc::now().timestamp();
let body_hash = SHA256(request_body);
let message = method + path + timestamp + body_hash;
let signature = HMAC-SHA256(secret, message);

// 2. Add headers
X-Storage-Signature: <signature>
X-Storage-Timestamp: <timestamp>
X-Storage-Body-Hash: <body_hash>
```

#### Signature Verification (Storage Node)

```rust
// 1. Extract headers
signature = request.headers["X-Storage-Signature"]
timestamp = request.headers["X-Storage-Timestamp"]
body_hash = request.headers["X-Storage-Body-Hash"]

// 2. Check timestamp (replay protection)
if |now - timestamp| > 300 seconds:
    reject with 401

// 3. Verify signature
expected = HMAC-SHA256(secret, method + path + timestamp + body_hash)
if signature != expected:
    reject with 401
```

### Configuration

**Generate a strong secret:**
```bash
openssl rand -base64 32
```

**Configure both CDN and storage nodes:**
```env
# Must be identical on all nodes
STORAGE_SIGNING_SECRET=<your-generated-secret>
```

### Protected Operations

All storage operations are signed:
- **PUT** `/chunks/{checksum}` - Upload file
- **GET** `/chunks/{checksum}` - Download file
- **DELETE** `/chunks/{checksum}` - Delete file

### Replay Attack Protection

Requests with timestamps older than 5 minutes are rejected. This prevents attackers from capturing and replaying valid requests.

### Testing

```bash
# Manually craft a signed request (for testing)
METHOD="GET"
PATH="/chunks/abc123"
TIMESTAMP=$(date +%s)
BODY_HASH=$(echo -n "" | sha256sum | cut -d' ' -f1)
MESSAGE="$METHOD$PATH$TIMESTAMP$BODY_HASH"
SIGNATURE=$(echo -n "$MESSAGE" | openssl dgst -sha256 -hmac "$SECRET" | cut -d' ' -f2)

curl -X GET "http://localhost:8083/chunks/abc123" \
  -H "X-Storage-Signature: $SIGNATURE" \
  -H "X-Storage-Timestamp: $TIMESTAMP" \
  -H "X-Storage-Body-Hash: $BODY_HASH"
```

---

## 4. Token Blacklist / Immediate Revocation

### Implementation

**Location**: [cdn/src/auth.rs](cdn/src/auth.rs)
**Migration**: [cdn/migrations/2025-11-12-022954-0000_create_token_blacklist/](cdn/migrations/2025-11-12-022954-0000_create_token_blacklist/)

JWT tokens now include a unique identifier (JTI) and can be immediately revoked.

### Database Schema

```sql
CREATE TABLE token_blacklist (
    id SERIAL PRIMARY KEY,
    jti VARCHAR(255) NOT NULL UNIQUE,
    user_id INTEGER NOT NULL REFERENCES users(id),
    token_type VARCHAR(20) NOT NULL,  -- 'access' or 'refresh'
    revoked_at TIMESTAMP NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMP NOT NULL,
    reason VARCHAR(255)
);

CREATE INDEX idx_token_blacklist_jti ON token_blacklist(jti);
CREATE INDEX idx_token_blacklist_expires_at ON token_blacklist(expires_at);
```

### JWT Structure

**Before:**
```json
{
  "sub": 123,
  "exp": 1234567890,
  "iat": 1234567800
}
```

**After:**
```json
{
  "sub": 123,
  "jti": "a1b2c3d4e5f6...",  // Unique token ID
  "exp": 1234567890,
  "iat": 1234567800
}
```

### Token Lifecycle

#### 1. Token Minting
```rust
// Generate unique JTI
let jti = hex::encode(rand::random::<[u8; 16]>());

// Include in JWT claims
let claims = Claims { sub: user_id, jti, exp, iat };
let token = encode(&claims, secret)?;
```

#### 2. Token Verification
```rust
// Decode and validate
let claims = decode(&token, secret)?;

// Check blacklist
if is_token_blacklisted(pool, &claims.jti)? {
    return Err("Token has been revoked");
}
```

#### 3. Token Revocation (Logout)
```rust
// Extract JTI from access and refresh tokens
let access_jti = decode(&access_token)?.jti;
let refresh_jti = decode(&refresh_token)?.jti;

// Blacklist both tokens
blacklist_token(pool, access_jti, user_id, "access", access_exp, "User logout")?;
blacklist_token(pool, refresh_jti, user_id, "refresh", refresh_exp, "User logout")?;

// Tokens are now immediately invalid
```

### Cleanup

Expired tokens are automatically cleaned up:

```rust
// Delete blacklist entries for expired tokens
DELETE FROM token_blacklist
WHERE expires_at < NOW();
```

Run periodically via cron:
```bash
# Clean up expired blacklist entries daily
0 2 * * * psql $DATABASE_URL -c "DELETE FROM token_blacklist WHERE expires_at < NOW();"
```

### Use Cases

1. **User Logout**: Immediately invalidate all tokens
2. **Security Breach**: Revoke specific user's tokens
3. **Account Suspension**: Revoke all tokens for an account
4. **Compromised Token**: Revoke individual token by JTI

### API Example

```bash
# Logout (revokes tokens immediately)
curl -X POST http://localhost:8080/auth/logout \
  -H "Authorization: Bearer $ACCESS_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"refresh_token": "'$REFRESH_TOKEN'"}'

# Try to use the same token (will fail with 401)
curl http://localhost:8080/files \
  -H "Authorization: Bearer $ACCESS_TOKEN"
# Response: 401 Unauthorized - Token has been revoked
```

---

## Security Best Practices

### Environment Configuration

**Required in Production:**
```env
# Strong JWT secrets (32+ bytes)
JWT_ACCESS_SECRET=$(openssl rand -base64 32)
JWT_REFRESH_SECRET=$(openssl rand -base64 32)

# Strong storage signing secret (32+ bytes)
STORAGE_SIGNING_SECRET=$(openssl rand -base64 32)

# Optional but recommended password pepper
ARGON2_PEPPER=$(openssl rand -base64 32)

# TLS must be enabled
USE_TLS=true
ACCEPT_INVALID_TLS_CERTS=false  # MUST be false in production

# HTTPS storage nodes only
STORAGE_NODES=https://storage1.example.com,https://storage2.example.com
```

### Secret Management

**Never:**
- Commit secrets to git
- Use default/example secrets
- Share secrets between environments
- Store secrets in plain text

**Always:**
- Use environment variables
- Generate strong random secrets
- Rotate secrets periodically
- Use different secrets per environment

### Token Configuration

```env
# Short access token lifetime (15 minutes)
ACCESS_TOKEN_TTL_MIN=15

# Long refresh token lifetime (30 days)
REFRESH_TOKEN_TTL_DAYS=30
```

### Rate Limiting

```env
# Prevent brute force attacks
RATE_LIMIT_PER_SECOND=20
RATE_LIMIT_BURST=40
```

### CORS Configuration

```env
# Only allow specific origins
CORS_ALLOW_ORIGIN=https://app.example.com
```

---

## Security Checklist

### Pre-Production

- [ ] Generate strong secrets for all services
- [ ] Obtain valid TLS certificates (Let's Encrypt or commercial CA)
- [ ] Set `ACCEPT_INVALID_TLS_CERTS=false`
- [ ] Update all `STORAGE_NODES` to use `https://` URLs
- [ ] Configure firewall rules (storage nodes should only accept from CDN)
- [ ] Set appropriate file permissions on certificates
- [ ] Enable automated certificate renewal
- [ ] Configure token blacklist cleanup job
- [ ] Test CSRF protection on all endpoints
- [ ] Verify request signing on all storage operations
- [ ] Test token revocation flow

### Post-Production

- [ ] Monitor authentication logs for suspicious activity
- [ ] Rotate secrets every 90 days
- [ ] Review and revoke unused tokens
- [ ] Update TLS certificates before expiration
- [ ] Monitor storage node signature failures
- [ ] Test disaster recovery procedures

---

## Threat Model

### Threats Mitigated

| Threat | Mitigation | Status |
|--------|-----------|--------|
| CSRF Attacks | Custom header validation | ✅ Implemented |
| Man-in-the-Middle | TLS encryption | ✅ Implemented |
| Replay Attacks | Timestamp validation | ✅ Implemented |
| Unauthorized Storage Access | Request signing | ✅ Implemented |
| Token Theft | Short TTL + immediate revocation | ✅ Implemented |
| Brute Force | Rate limiting | ✅ Implemented |
| SQL Injection | Parameterized queries (Diesel ORM) | ✅ Implemented |
| XSS | Content-Type headers, CSP | ⚠️ Partial |
| Password Attacks | Argon2id + pepper | ✅ Implemented |

### Future Enhancements

- [ ] Content Security Policy (CSP) headers
- [ ] Subresource Integrity (SRI) for static assets
- [ ] API request rate limiting per user
- [ ] Anomaly detection for authentication attempts
- [ ] Two-factor authentication (2FA)
- [ ] OAuth2/OIDC integration
- [ ] Audit logging for sensitive operations
- [ ] Automated security scanning in CI/CD

---

## Reporting Security Issues

If you discover a security vulnerability, please email security@example.com instead of opening a public issue.

Include:
- Description of the vulnerability
- Steps to reproduce
- Potential impact
- Suggested fix (if any)

We will respond within 48 hours and work with you to address the issue.

---

## References

- [OWASP Top 10](https://owasp.org/www-project-top-ten/)
- [OWASP CSRF Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html)
- [JWT Best Practices](https://tools.ietf.org/html/rfc8725)
- [TLS Best Practices](https://wiki.mozilla.org/Security/Server_Side_TLS)
- [HMAC-SHA256 Specification](https://tools.ietf.org/html/rfc2104)
