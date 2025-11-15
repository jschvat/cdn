# TLS Configuration for CDN Storage Nodes

This guide explains how to configure TLS/HTTPS for secure communication between the CDN origin server and storage nodes.

## Security Architecture

The storage nodes now support two critical security features:

1. **Request Signing**: All requests are signed with HMAC-SHA256 to prevent unauthorized access
2. **TLS/HTTPS**: All communication is encrypted to prevent eavesdropping and man-in-the-middle attacks

## Quick Start (Development)

### 1. Generate Self-Signed Certificates

For development and testing, generate self-signed certificates:

```bash
cd cdn-storage
./generate-certs.sh
```

This creates:
- `certs/cert.pem` - SSL certificate
- `certs/key.pem` - Private key

### 2. Configure Storage Node

Update your `.env` file:

```env
# Enable TLS
USE_TLS=true
TLS_CERT_PATH=./certs/cert.pem
TLS_KEY_PATH=./certs/key.pem

# Request signing secret (must match CDN origin)
STORAGE_SIGNING_SECRET=your-shared-secret-key

# Port configuration
PORT=8083
```

### 3. Configure CDN Origin

Update the CDN's `.env` file:

```env
# Use https:// URLs for storage nodes
STORAGE_NODES=https://localhost:8083

# Request signing secret (must match storage nodes)
STORAGE_SIGNING_SECRET=your-shared-secret-key

# Accept self-signed certificates (DEVELOPMENT ONLY)
ACCEPT_INVALID_TLS_CERTS=true
```

### 4. Start Services

```bash
# Start storage node
cd cdn-storage
cargo run

# Start CDN origin
cd ../cdn
cargo run
```

## Production Setup

### 1. Obtain Valid TLS Certificates

For production, use certificates from a trusted Certificate Authority (CA):

#### Option A: Let's Encrypt (Free, Automated)

```bash
# Install certbot
sudo apt-get install certbot

# Generate certificates
sudo certbot certonly --standalone -d storage1.example.com

# Certificates will be in:
# /etc/letsencrypt/live/storage1.example.com/fullchain.pem
# /etc/letsencrypt/live/storage1.example.com/privkey.pem
```

#### Option B: Commercial CA

Purchase and download certificates from your CA, then convert to PEM format if needed.

### 2. Configure Production Storage Node

```env
USE_TLS=true
TLS_CERT_PATH=/etc/letsencrypt/live/storage1.example.com/fullchain.pem
TLS_KEY_PATH=/etc/letsencrypt/live/storage1.example.com/privkey.pem
STORAGE_SIGNING_SECRET=<strong-random-secret>
PORT=443
```

### 3. Configure Production CDN Origin

```env
# Production storage nodes with valid certificates
STORAGE_NODES=https://storage1.example.com,https://storage2.example.com

# Shared secret for request signing
STORAGE_SIGNING_SECRET=<same-as-storage-nodes>

# CRITICAL: Disable self-signed certificate acceptance
ACCEPT_INVALID_TLS_CERTS=false
```

### 4. Set File Permissions

Protect your certificates and keys:

```bash
# Set proper ownership (run as root)
sudo chown cdn-storage:cdn-storage /etc/letsencrypt/live/storage1.example.com/*.pem
sudo chmod 600 /etc/letsencrypt/live/storage1.example.com/privkey.pem
sudo chmod 644 /etc/letsencrypt/live/storage1.example.com/fullchain.pem
```

### 5. Automate Certificate Renewal

Let's Encrypt certificates expire after 90 days. Set up automatic renewal:

```bash
# Add to crontab
0 0 * * 0 certbot renew --quiet --deploy-hook "systemctl restart cdn-storage"
```

## Security Considerations

### Development vs Production

| Setting | Development | Production |
|---------|------------|------------|
| Certificates | Self-signed | CA-signed |
| `USE_TLS` | true | true |
| `ACCEPT_INVALID_TLS_CERTS` | true | **false** |
| Secret Strength | Any | Strong (32+ bytes) |

### Generating Strong Secrets

```bash
# Generate a secure random secret
openssl rand -base64 32
```

Use the same secret for both CDN origin and all storage nodes.

### Request Signing

Every request includes:
- `X-Storage-Signature`: HMAC-SHA256 signature
- `X-Storage-Timestamp`: Unix timestamp (replay protection)
- `X-Storage-Body-Hash`: SHA256 hash of request body

Requests are rejected if:
- Signature is invalid
- Timestamp is older than 5 minutes
- Timestamp is in the future (clock skew protection)

### TLS Configuration

The storage node uses:
- Rustls 0.21 (modern, memory-safe TLS implementation)
- TLS 1.2 and 1.3 support
- Secure cipher suites by default
- No client authentication required

## Troubleshooting

### Certificate Errors

**Error**: `Failed to open certificate file`

Solution: Verify file paths and permissions:
```bash
ls -la certs/cert.pem certs/key.pem
```

**Error**: `Failed to parse certificate`

Solution: Ensure certificates are in PEM format:
```bash
openssl x509 -in certs/cert.pem -text -noout
```

### Connection Errors

**Error**: `SSL certificate problem: self signed certificate`

Solution: In development, set `ACCEPT_INVALID_TLS_CERTS=true` in CDN `.env`

**Error**: `Connection refused`

Solution: Verify storage node is running and listening on correct port:
```bash
netstat -tlnp | grep 8083
```

### Signature Errors

**Error**: `Invalid signature`

Solution: Verify `STORAGE_SIGNING_SECRET` matches on both CDN and storage nodes.

**Error**: `Request timestamp too old`

Solution: Check system clock synchronization:
```bash
timedatectl status
# If needed, sync clocks
sudo ntpdate -s time.nist.gov
```

## Architecture Diagram

```
┌─────────────────┐         HTTPS (TLS)           ┌──────────────────┐
│                 │◄──────────────────────────────►│                  │
│   CDN Origin    │   + HMAC-SHA256 Signing       │  Storage Node 1  │
│                 │   + Timestamp Validation       │  (Port 8083)     │
└─────────────────┘                                └──────────────────┘
         │
         │         HTTPS (TLS)                      ┌──────────────────┐
         └─────────────────────────────────────────►│                  │
                   + HMAC-SHA256 Signing            │  Storage Node 2  │
                   + Timestamp Validation           │  (Port 8084)     │
                                                    └──────────────────┘
```

## Certificate Formats

### Supported Formats

- **Certificate**: PEM-encoded X.509
- **Private Key**: PKCS#8 PEM-encoded

### Converting Formats

If you have certificates in other formats:

```bash
# DER to PEM
openssl x509 -inform DER -in cert.der -outform PEM -out cert.pem

# PKCS#1 to PKCS#8
openssl pkcs8 -topk8 -inform PEM -outform PEM -in key.pem -out key_pkcs8.pem -nocrypt
```

## Performance Impact

TLS adds minimal overhead:
- ~1-2ms latency per request
- ~5% CPU overhead for encryption
- Negligible memory impact

The security benefits far outweigh these minor costs.

## References

- [Rustls Documentation](https://docs.rs/rustls/)
- [Let's Encrypt](https://letsencrypt.org/)
- [Actix-web TLS Examples](https://github.com/actix/examples/tree/master/https-tls)
