# CDN Architecture Comparison & Recommendations

## Industry Standards (S3 + CloudFront / Cloudinary)

### Amazon S3 + CloudFront + Lambda@Edge

```
┌─────────────────────────────────────────────────────────────────┐
│                         User Request                             │
└────────────────────────────────┬────────────────────────────────┘
                                 ▼
                    ┌────────────────────────┐
                    │   Route53 (GeoDNS)     │ ← Geographic routing
                    │   cdn.example.com      │
                    └────────────┬───────────┘
                                 ▼
              ┌──────────────────────────────────┐
              │  CloudFront Edge (400+ locations) │
              │  - Edge caching (TTL-based)       │
              │  - Lambda@Edge (transformations)  │
              │  - TLS termination                │
              │  - Compression (auto)             │
              └──────────────┬───────────────────┘
                             ▼
                    Cache MISS? Fetch origin
                             ▼
              ┌─────────────────────────────┐
              │   Origin (S3 bucket)        │
              │   - Object storage only     │
              │   - No compute              │
              │   - Versioning              │
              │   - Lifecycle policies      │
              └─────────────────────────────┘
```

**Key Features:**
1. **Edge-first**: Process at edge, origin is dumb storage
2. **Lazy transformations**: Lambda@Edge generates variants on-demand
3. **Immutable URLs**: Cache forever with cache busting via query params
4. **Geographic routing**: DNS sends users to nearest edge
5. **Multi-tier caching**: Browser → Edge → Regional → Origin
6. **Smart invalidation**: Cache purging via API
7. **Format negotiation**: Serve WebP/AVIF based on Accept headers

### Cloudinary Architecture

```
User Request → GeoDNS → Edge CDN → Transform Worker → Storage
                                    ↓
                              Edge Cache (forever)
```

**URL Pattern:**
```
https://res.cloudinary.com/{cloud}/{type}/{transformations}/{id}.{format}
                                          ^^^^^^^^^^^^^^^^^^^
                                          w_800,h_600,f_webp,q_auto
```

**Features:**
- URL-based transformations (w, h, f, q, crop, gravity, etc.)
- Automatic format selection (f_auto → WebP/AVIF)
- Quality optimization (q_auto)
- Face detection cropping
- Video transcoding
- PDF to image conversion
- Responsive images (DPR, srcset)

---

## Our Current Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                      User Request                            │
└──────────────────────────────┬──────────────────────────────┘
                               ▼
                    ┌────────────────────┐
                    │  GeoDNS (basic)    │ ← Ping-based routing
                    └──────────┬─────────┘
                               ▼
         ┌─────────────────────────────────────┐
         │  Edge Server (port 8081)            │
         │  ✅ On-demand transformations       │
         │  ✅ Local cache (filesystem)        │
         │  ✅ Request coalescing              │
         │  ✅ Stale-while-revalidate          │
         │  ✅ Compression (gzip/br/zstd)      │
         │  ❌ Only handles /media/* routes    │
         │  ❌ No /s/ short URL support        │
         │  ❌ No smart format negotiation     │
         └──────────────┬──────────────────────┘
                        ▼
         Cache MISS? Fetch from origin/storage
                        ▼
    ┌──────────────────────────────────────────┐
    │  Origin Server (port 8080)               │
    │  - API server (upload, auth)             │
    │  - Metadata database (PostgreSQL)        │
    │  - File location registry                │
    │  - Short URL mapping                     │
    │  - Job processing                        │
    │  ✅ Short URLs (/s/{slug})               │
    │  ✅ Signed storage requests              │
    │  ❌ Still serves files directly          │
    │  ❌ Bypasses edge for /s/ URLs           │
    └──────────────┬───────────────────────────┘
                   ▼
    ┌──────────────────────────────────────────┐
    │  Storage Servers (port 8083)             │
    │  - Chunk storage (by checksum)           │
    │  - Signed request auth                   │
    │  - Variant storage (/variants/)          │
    │  ✅ Distributed storage                  │
    │  ✅ Request signing                      │
    │  ❌ No compute                           │
    └──────────────────────────────────────────┘
```

---

## Gap Analysis

### ✅ What We Have (Good!)

1. **On-demand transformations** - Like Cloudinary
2. **Edge caching** - Like CloudFront
3. **Distributed storage** - Like S3
4. **Request signing** - Security
5. **Latency-based routing** - Smart node selection
6. **Stale-while-revalidate** - Performance optimization
7. **Request coalescing** - Thundering herd protection
8. **Multiple compression formats** - Bandwidth optimization

### ❌ What's Missing

| Feature | Industry Standard | Our System | Impact |
|---------|------------------|------------|--------|
| **Short URLs at Edge** | Yes | No | Short URLs bypass edge cache |
| **Format Auto-Negotiation** | Yes (f_auto) | No | Serve WebP/AVIF automatically |
| **Video Transcoding** | Yes | No | Can't optimize video |
| **Smart Cropping** | Yes (gravity, face detection) | No | Manual crop parameters only |
| **Multi-file Support** | Yes (any file type) | Partial (images only for transforms) | CSS/JS/PDF can't use edge transformations |
| **Cache Invalidation API** | Yes | Manual | Hard to purge stale content |
| **Regional Edge Tiers** | Yes (multi-tier) | No (single edge) | No regional caching |
| **Origin Shield** | Yes | No | Origin can be overwhelmed |
| **Signed URLs** | Yes (temporary access) | Partial | No time-limited file access |
| **Analytics/Logging** | Yes (detailed) | Basic | Limited visibility |

---

## Recommended Architecture

### Architecture Goal
**"Every request goes through edge. Edge handles transformations, routing, and caching. Origin is API-only."**

```
┌─────────────────────────────────────────────────────────────────┐
│                         User Request                             │
│    https://cdn.example.com/s/abc123?w=800&f=auto                │
└────────────────────────────────┬────────────────────────────────┘
                                 ▼
                    ┌────────────────────────┐
                    │   GeoDNS (Route53)     │
                    │   - Health checks      │
                    │   - Latency routing    │
                    │   - Failover           │
                    └────────────┬───────────┘
                                 ▼
              ┌──────────────────────────────────────────┐
              │  Edge Servers (Distributed)              │
              │                                          │
              │  Routes:                                 │
              │  ✅ /media/{path}?transforms             │
              │  ✅ /s/{slug}?transforms   ← NEW!        │
              │  ✅ /assets/{path}         ← NEW!        │
              │  ✅ /_next/image           ← NEW!        │
              │                                          │
              │  Features:                               │
              │  - On-demand transformations             │
              │  - Format auto-negotiation (Accept)      │
              │  - Smart caching (immutable URLs)        │
              │  - Compression (auto)                    │
              │  - Request coalescing                    │
              │  - Stale-while-revalidate                │
              │  - Origin shield (regional cache)        │
              └──────────────┬───────────────────────────┘
                             ▼
                    Cache MISS or Metadata Lookup
                             ▼
              ┌─────────────────────────────────────────┐
              │   Origin API Server (Single Instance)    │
              │                                          │
              │   Responsibilities:                      │
              │   - Authentication                       │
              │   - File metadata (PostgreSQL)           │
              │   - Short URL mapping                    │
              │   - Upload handling                      │
              │   - Location registry                    │
              │   - Job scheduling                       │
              │                                          │
              │   Does NOT serve files directly!         │
              │   Edge handles ALL file serving          │
              └──────────────┬──────────────────────────┘
                             ▼
                    Distribute to storage
                             ▼
              ┌─────────────────────────────────────────┐
              │   Storage Cluster (Multi-region)        │
              │                                          │
              │   - Chunk storage (by checksum)          │
              │   - Replication across regions           │
              │   - Signed requests only                 │
              │   - Health monitoring                    │
              │   - No public access                     │
              └─────────────────────────────────────────┘
```

---

## Implementation Plan

### Phase 1: Edge-First Routing ⭐ (High Priority)

**Goal:** All traffic goes through edge servers

**Changes:**

1. **Add Short URL Handler to Edge**
   ```rust
   // cdn-edge/src/main.rs
   .route("/s/{slug}", web::get().to(resolve_short_link))
   ```
   - Edge calls origin API to resolve slug → file metadata
   - Edge fetches from storage and transforms
   - Supports transformation parameters: `/s/abc123?w=800&f=webp`

2. **Add Generic File Handler to Edge**
   ```rust
   .route("/f/{checksum}", web::get().to(serve_file))
   .route("/assets/{path:.*}", web::get().to(serve_asset))
   ```
   - Serve any file type through edge
   - Apply appropriate caching headers
   - Compress text files (CSS, JS, HTML, JSON)

3. **Format Auto-Negotiation**
   ```rust
   fn negotiate_format(accept_header: &str, params: &TransformParams) -> String {
       if params.f == Some("auto") {
           if accept_header.contains("image/avif") { return "avif"; }
           if accept_header.contains("image/webp") { return "webp"; }
       }
       params.f.unwrap_or("original")
   }
   ```

### Phase 2: Smart Features

**Goal:** Match Cloudinary feature set

**Features:**

1. **Smart Quality (q_auto)**
   - Analyze image complexity
   - Reduce quality for photos, keep high for graphics
   - Balance file size vs visual quality

2. **Responsive Images**
   - DPR parameter (device pixel ratio)
   - Automatic srcset generation
   - Bandwidth-aware quality

3. **Video Transcoding** (Future)
   - FFmpeg integration
   - HLS/DASH streaming
   - Thumbnail extraction

4. **Advanced Transformations**
   - Smart cropping (gravity: face, center, auto)
   - Watermarking
   - Text overlays
   - Image effects (blur, sharpen, filters)

### Phase 3: Production Hardening

**Goal:** Enterprise-grade reliability

**Features:**

1. **Cache Purging API**
   ```
   POST /cache/purge
   {
     "paths": ["/media/*", "/s/abc123"],
     "type": "soft|hard"
   }
   ```

2. **Origin Shield**
   - Regional cache layer between edge and origin
   - Reduces origin load 10x
   - Collapses requests from multiple edges

3. **Analytics Pipeline**
   - Request logging (edge → analytics DB)
   - Real-time metrics (Prometheus/Grafana)
   - Cache hit rates, bandwidth, latency

4. **Security Enhancements**
   - Signed URLs with expiration
   - Rate limiting per client
   - DDoS protection
   - Bot detection

---

## File Type Handling Strategy

### Images (✅ Current)
- **Format:** JPEG, PNG, WebP, AVIF, GIF
- **Transformations:** Resize, crop, format conversion, quality
- **Cache:** Aggressive (immutable URLs)

### Video (🚧 Future)
- **Format:** MP4, WebM, HLS, DASH
- **Transformations:** Transcode, resize, bitrate, thumbnail
- **Cache:** Aggressive, chunked for streaming

### Documents (📄 New)
- **Format:** PDF, TXT, MD
- **Transformations:** PDF → image, syntax highlighting
- **Cache:** Moderate (can change)

### Code/Assets (📦 New)
- **Format:** JS, CSS, HTML, JSON
- **Transformations:** Minification, compression
- **Cache:** Aggressive (with versioning)

### Archives (📦 New)
- **Format:** ZIP, TAR, GZ
- **Transformations:** None (serve as-is)
- **Cache:** Aggressive

---

## URL Scheme Recommendations

### Current (Mixed Responsibilities)
```
# Origin-served (bypasses edge)
http://localhost:8080/s/abc123              # Short URL
http://localhost:8080/api/files             # API

# Edge-served (transformations)
http://localhost:8081/media/checksum?w=800  # Media with transforms
```

### Recommended (Edge-First)
```
# All public content through edge
https://cdn.example.com/s/abc123?w=800&f=auto     # Short URL + transforms
https://cdn.example.com/i/checksum?w=800          # Image direct
https://cdn.example.com/v/checksum?q=720p         # Video direct
https://cdn.example.com/f/checksum                # File (any type)
https://cdn.example.com/a/style.css               # Asset (versioned)

# API through origin (authenticated)
https://api.example.com/files                     # Upload, metadata
https://api.example.com/auth                      # Authentication
https://api.example.com/admin                     # Admin panel
```

---

## Key Architectural Principles

### 1. **Edge-First**
Every public request goes through edge. Origin is API-only.

### 2. **Immutable URLs**
Once generated, a transformation is cached forever. Use cache busting for updates.

### 3. **Lazy Generation**
Don't pre-generate variants. Generate on first request, cache forever.

### 4. **Smart Defaults**
`f=auto`, `q=auto`, `dpr=auto` - optimize automatically

### 5. **Separation of Concerns**
- **Edge:** Serving, caching, transformations
- **Origin:** API, metadata, orchestration
- **Storage:** Dumb blob storage

### 6. **Geographic Distribution**
Data should be close to users. Use GeoDNS + regional storage.

### 7. **Fail-Safe**
Stale content is better than no content. Serve stale on error.

---

## Next Steps

### Immediate (This Week)
1. ✅ Add `/s/{slug}` handler to edge server
2. ✅ Support transformation parameters on short URLs
3. ✅ Add format auto-negotiation (Accept header)
4. ✅ Add generic file handler to edge

### Short-term (This Month)
1. Implement cache purging API
2. Add signed URLs with expiration
3. Improve GeoDNS (health checks, failover)
4. Add analytics/logging pipeline

### Long-term (This Quarter)
1. Video transcoding support
2. Advanced image transformations (smart crop, face detection)
3. Multi-region storage replication
4. Origin shield / regional cache tiers

---

## Comparison Summary

| Feature | AWS S3+CloudFront | Cloudinary | Our System (Current) | Our System (Recommended) |
|---------|------------------|------------|---------------------|--------------------------|
| **Edge Caching** | ✅ | ✅ | ✅ | ✅ |
| **On-demand Transforms** | ✅ Lambda@Edge | ✅ | ✅ Images only | ✅ All media |
| **Short URLs** | ❌ | ✅ | ⚠️ Origin only | ✅ Edge |
| **Format Auto** | ❌ | ✅ | ❌ | ✅ |
| **Video Transcoding** | ❌ | ✅ | ❌ | 🚧 Future |
| **Smart Cropping** | ❌ | ✅ | ❌ | 🚧 Future |
| **Multi-file Types** | ✅ | ⚠️ Media only | ⚠️ Images only | ✅ All types |
| **Geographic Routing** | ✅ | ✅ | ⚠️ Basic | ✅ Enhanced |
| **Cache Invalidation** | ✅ API | ✅ API | ❌ Manual | ✅ API |
| **Signed URLs** | ✅ | ✅ | ❌ | ✅ |
| **Analytics** | ✅ CloudWatch | ✅ Dashboard | ❌ | ✅ |

**Legend:**
- ✅ Fully supported
- ⚠️ Partially supported / Limited
- ❌ Not supported
- 🚧 Planned
