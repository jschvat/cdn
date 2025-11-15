# Edge Server System

Complete guide to deploying and managing the CDN edge server infrastructure for global content delivery.

## Overview

The edge server system provides:
- **Geographic Distribution**: Place servers closer to users worldwide
- **Intelligent Routing**: Automatically route users to the nearest edge server
- **Automatic Caching**: Edge servers cache content on first request
- **Proactive Distribution**: Origin can push files to edge servers
- **Health Monitoring**: Real-time monitoring of edge server status
- **Automatic Failover**: Route to healthy servers automatically
- **Request Coalescing**: Prevents thundering herd by coalescing duplicate requests
- **Stale-While-Revalidate**: Serves stale content immediately while refreshing in background (zero cache-miss latency)
- **Smart Compression**: Automatic content-aware compression (Brotli/Gzip) for optimal bandwidth usage

## Architecture

```
┌─────────────┐
│   Client    │
└──────┬──────┘
       │ 1. Request nearest edge
       ↓
┌─────────────────┐           ┌──────────────────┐
│   CDN Origin    │◄──────────┤  Edge Manager    │
│  (Port 8080)    │           │  (Geographic     │
└────────┬────────┘           │   Routing)       │
         │                    └──────────────────┘
         │ 2. Returns edge URL
         │
         ↓
┌─────────────────┐
│   Edge Server   │──┐
│   US-East       │  │ 3. Cache miss → Fetch from origin
│  (Port 8081)    │◄─┘
└─────────────────┘
         │
         │ 4. Return cached content
         ↓
┌─────────────┐
│   Client    │
└─────────────┘
```

## Quick Start

### 1. Configure Origin Server

Update CDN `.env`:
```env
# Edge servers (comma-separated URLs)
EDGE_SERVERS=http://localhost:8081,http://localhost:8082

# Admin token for edge communication
ADMIN_TOKEN=your-secure-admin-token
```

### 2. Start Edge Servers

**Edge Server 1 (US-East simulation)**:
```bash
cd cdn-edge
cp .env.example .env

# Edit .env
ORIGIN_URL=http://localhost:8080
EDGE_ID=edge-us-east
GEO_LOCATION=40.7128,-74.0060  # New York coordinates
PORT=8081
ADMIN_TOKEN=your-secure-admin-token

cargo run
```

**Edge Server 2 (EU-West simulation)**:
```bash
cd cdn-edge
cp .env .env.eu-west

# Edit .env.eu-west
ORIGIN_URL=http://localhost:8080
EDGE_ID=edge-eu-west
GEO_LOCATION=51.5074,-0.1278  # London coordinates
PORT=8082
ADMIN_TOKEN=your-secure-admin-token

DOTENV_PATH=.env.eu-west cargo run
```

### 3. Test Geographic Routing

```bash
# Get nearest edge for New York location
curl "http://localhost:8080/api/nearest-edge?latitude=40.7128&longitude=-74.0060"

# Response:
# {
#   "edge_id": "edge-us-east",
#   "base_url": "http://localhost:8081",
#   "distance_km": 0.0
# }

# Get nearest edge for London location
curl "http://localhost:8080/api/nearest-edge?latitude=51.5074&longitude=-0.1278"

# Response:
# {
#   "edge_id": "edge-eu-west",
#   "base_url": "http://localhost:8082",
#   "distance_km": 0.0
# }
```

## Edge Server Configuration

### Environment Variables

| Variable | Required | Default | Description |
|----------|----------|---------|-------------|
| `ORIGIN_URL` | Yes | - | CDN origin server URL |
| `EDGE_ID` | Yes | edge-default | Unique identifier for this edge |
| `GEO_LOCATION` | No | - | Latitude,longitude (e.g., "37.7749,-122.4194") |
| `PORT` | No | 8081 | HTTP port to listen on |
| `CACHE_DIR` | No | ./edge-cache | Local cache directory |
| `CACHE_MAX_SIZE_MB` | No | 1024 | Maximum cache size in MB |
| `CACHE_CLEANUP_INTERVAL_S` | No | 60 | Cache cleanup interval |
| `ENABLE_PREFETCH` | No | true | Enable file prefetching |
| `PREFETCH_INTERVAL_S` | No | 300 | Prefetch check interval |
| `HEALTH_CHECK_INTERVAL_S` | No | 30 | Health report interval |
| `ADMIN_TOKEN` | Yes | - | Admin token (must match origin) |
| `ACCEPT_INVALID_TLS_CERTS` | No | false | Accept self-signed certs (dev only) |

### Geographic Coordinates

Use [LatLong.net](https://www.latlong.net/) to find coordinates for your edge server locations.

**Example Locations**:
- **US East (New York)**: `40.7128,-74.0060`
- **US West (San Francisco)**: `37.7749,-122.4194`
- **EU West (London)**: `51.5074,-0.1278`
- **EU Central (Frankfurt)**: `50.1109,8.6821`
- **Asia Pacific (Tokyo)**: `35.6762,139.6503`
- **Asia Pacific (Singapore)**: `1.3521,103.8198`

## Features

### 1. Request Coalescing (Thundering Herd Prevention)

When multiple users simultaneously request the same uncached file, the edge server coalesces these requests into a single origin fetch:

```
100 simultaneous requests for same file
              ↓
         (Request Coalescing)
              ↓
    ONLY 1 request to origin
              ↓
    All 100 requests receive same response
```

**Benefits**:
- Prevents origin overload during traffic spikes
- Reduces bandwidth usage
- Faster response times for concurrent requests
- No duplicate fetches for the same content

### 2. Stale-While-Revalidate (Zero Cache-Miss Latency)

Edge servers serve stale content immediately while refreshing in the background:

```
Request for stale content (>1 hour old, <2 hours old)
              ↓
    Serve stale content IMMEDIATELY (0ms latency!)
              ↓
    Trigger background refresh from origin
              ↓
    Next request gets fresh content
```

**Configuration**:
- **TTL (Fresh)**: 1 hour - Content is considered fresh
- **Stale-While-Revalidate Window**: 2 hours - Content can be served stale while refreshing
- **Too Stale**: >2 hours old - Must revalidate before serving

**Benefits**:
- Eliminates cache-miss latency penalties
- Users always get instant responses
- Background updates keep content fresh
- Better user experience during origin outages

### 3. Smart Compression

Automatic content-aware compression based on client capabilities and content type:

```
Request with Accept-Encoding: br, gzip
              ↓
    Edge detects content type
              ↓
    Skip if pre-compressed (images, video, archives)
              ↓
    Select best compression: Brotli > Gzip
              ↓
    Apply if >10% size reduction
              ↓
    Return compressed content
```

**Compression Logic**:
- **Skip tiny files**: <1KB not worth compressing
- **Skip pre-compressed formats**: JPEG, PNG, WebP, MP4, ZIP, etc.
- **Prefer Brotli**: Better compression ratio (typically 15-20% better than Gzip)
- **Fallback to Gzip**: Universal browser support
- **Only use if beneficial**: Requires >10% size reduction

**Typical Compression Ratios**:
- **HTML/CSS/JS**: 60-70% reduction
- **JSON/XML**: 50-60% reduction
- **Text files**: 50-70% reduction
- **Already compressed**: 0% (skipped)

### 4. Automatic Caching

Edge servers automatically cache files on first request:

```
User Request → Edge Server
              ↓ (cache miss)
         Fetch from Origin
              ↓
         Store in Cache
              ↓
         Return to User

Subsequent Requests → Edge Server
                      ↓ (cache hit)
                 Return from Cache
```

### 5. Proactive File Distribution

Push files to all edge servers immediately:

```bash
# Push file ID 123 to all healthy edge servers
curl -X POST http://localhost:8080/admin/push-file/123 \
  -H "Authorization: Bearer your-admin-token"

# Response:
# {
#   "file_id": 123,
#   "filename": "example.jpg",
#   "pushed_to": 2,
#   "errors": []
# }
```

### 6. Prefetching

Edge servers automatically fetch popular files:

- Runs every 5 minutes (configurable)
- Fetches files uploaded in last 24 hours
- Only caches if not already present
- Reduces cache misses for popular content

### 7. Health Monitoring

Edge servers report health to origin every 30 seconds:

```bash
# View edge server status
curl http://localhost:8080/admin/edge-status

# Response:
# {
#   "total_edges": 2,
#   "healthy_edges": 2,
#   "edges": [
#     {
#       "edge_id": "edge-us-east",
#       "base_url": "http://localhost:8081",
#       "geo_location": {"latitude": 40.7128, "longitude": -74.0060},
#       "status": "Healthy",
#       "cache_hit_rate": 85.3,
#       "uptime_seconds": 3600
#     }
#   ]
# }
```

###  5. Geographic Routing

Automatically route users to nearest edge:

```javascript
// Frontend implementation
async function getNearestEdge(latitude, longitude) {
  const response = await fetch(
    `${ORIGIN_URL}/api/nearest-edge?latitude=${latitude}&longitude=${longitude}`
  );
  const edge = await response.json();
  return edge.base_url;
}

// Use geolocation API
navigator.geolocation.getCurrentPosition(async (position) => {
  const edgeUrl = await getNearestEdge(
    position.coords.latitude,
    position.coords.longitude
  );

  // Fetch file from nearest edge
  const fileUrl = `${edgeUrl}/media/path/to/file.jpg`;
});
```

### 8. Cache Invalidation

Invalidate cached files when updated:

```bash
# Invalidate specific file on all edges
curl -X POST http://localhost:8081/cache-invalidate \
  -H "Authorization: Bearer your-admin-token" \
  -H "Content-Type: application/json" \
  -d '"path/to/file.jpg"'
```

The origin automatically invalidates edge caches when files are deleted.

## Production Deployment

### Infrastructure Setup

#### Using Docker

**docker-compose.yml**:
```yaml
version: '3.8'

services:
  edge-us-east:
    build: ./cdn-edge
    ports:
      - "8081:8081"
    environment:
      - ORIGIN_URL=https://cdn.example.com
      - EDGE_ID=edge-us-east-1
      - GEO_LOCATION=40.7128,-74.0060
      - PORT=8081
      - ADMIN_TOKEN=${ADMIN_TOKEN}
      - CACHE_MAX_SIZE_MB=10240
    volumes:
      - edge-us-cache:/app/edge-cache
    restart: unless-stopped

  edge-eu-west:
    build: ./cdn-edge
    ports:
      - "8082:8081"
    environment:
      - ORIGIN_URL=https://cdn.example.com
      - EDGE_ID=edge-eu-west-1
      - GEO_LOCATION=51.5074,-0.1278
      - PORT=8081
      - ADMIN_TOKEN=${ADMIN_TOKEN}
      - CACHE_MAX_SIZE_MB=10240
    volumes:
      - edge-eu-cache:/app/edge-cache
    restart: unless-stopped

volumes:
  edge-us-cache:
  edge-eu-cache:
```

#### Using systemd

**/etc/systemd/system/cdn-edge.service**:
```ini
[Unit]
Description=CDN Edge Server
After=network.target

[Service]
Type=simple
User=cdn-edge
WorkingDirectory=/opt/cdn-edge
Environment=RUST_LOG=info
EnvironmentFile=/opt/cdn-edge/.env
ExecStart=/opt/cdn-edge/cdn-edge
Restart=always
RestartSec=10

[Install]
WantedBy=multi-user.target
```

### Load Balancing

Use a load balancer (nginx, HAProxy) in front of multiple edge servers in the same region:

**nginx.conf**:
```nginx
upstream edge_us_east {
    least_conn;
    server edge-us-east-1:8081;
    server edge-us-east-2:8081;
    server edge-us-east-3:8081;
}

server {
    listen 80;
    server_name edge-us-east.example.com;

    location / {
        proxy_pass http://edge_us_east;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_cache edge_cache;
        proxy_cache_valid 200 1h;
    }
}
```

### CDN Configuration

Update origin `.env` with production edge servers:

```env
EDGE_SERVERS=https://edge-us-east.example.com,https://edge-us-west.example.com,https://edge-eu-west.example.com,https://edge-asia-pacific.example.com
```

## Monitoring

### Edge Server Metrics

Each edge server exposes a `/metrics` endpoint:

```bash
curl http://localhost:8081/metrics

# Response:
# {
#   "cache_hits": 1523,
#   "cache_misses": 234,
#   "total_requests": 1757,
#   "uptime_start": 1699564800
# }
```

### Health Check

```bash
curl http://localhost:8081/health

# Response:
# {
#   "status": "healthy",
#   "edge_id": "edge-us-east",
#   "geo_location": "40.7128,-74.0060",
#   "cache_size_bytes": 524288000,
#   "cache_max_bytes": 1073741824,
#   "cache_usage_percent": 48.8,
#   "cache_hits": 1523,
#   "cache_misses": 234,
#   "cache_hit_rate": 86.7,
#   "uptime_seconds": 7200
# }
```

### Prometheus Integration

Export metrics to Prometheus for monitoring:

```yaml
# prometheus.yml
scrape_configs:
  - job_name: 'cdn-edge'
    static_configs:
      - targets:
        - 'edge-us-east:8081'
        - 'edge-us-west:8081'
        - 'edge-eu-west:8081'
    metrics_path: '/metrics'
```

## Troubleshooting

### Edge Server Not Receiving Files

1. **Check network connectivity**:
   ```bash
   # From edge server
   curl http://origin:8080/health
   ```

2. **Verify admin token**:
   ```bash
   # Check edge logs for authentication errors
   journalctl -u cdn-edge -f
   ```

3. **Check firewall rules**:
   ```bash
   # Edge server must reach origin on port 8080
   telnet origin 8080
   ```

### High Cache Miss Rate

1. **Increase cache size**:
   ```env
   CACHE_MAX_SIZE_MB=10240  # 10GB
   ```

2. **Enable prefetching**:
   ```env
   ENABLE_PREFETCH=true
   PREFETCH_INTERVAL_S=180  # Check every 3 minutes
   ```

3. **Push files proactively**:
   ```bash
   # After uploading important files
   curl -X POST http://origin:8080/admin/push-file/{file_id}
   ```

### Edge Server Marked Offline

1. **Check health check interval**:
   ```env
   HEALTH_CHECK_INTERVAL_S=30
   ```

2. **Verify origin reachability**:
   ```bash
   curl -X POST http://origin:8080/admin/edge-health \
     -H "Authorization: Bearer $ADMIN_TOKEN" \
     -d '{...}'
   ```

3. **Check origin logs**:
   ```bash
   # Look for edge health reports
   grep "edge-health" /var/log/cdn/origin.log
   ```

## Best Practices

1. **Use TLS in Production**: Always use HTTPS for edge-to-origin communication
2. **Set Appropriate Cache Size**: Monitor disk usage and adjust `CACHE_MAX_SIZE_MB`
3. **Deploy to Multiple Regions**: Cover major user populations
4. **Monitor Cache Hit Rates**: Aim for >80% hit rate
5. **Use CDN for Static Assets**: Edge servers are optimized for immutable content
6. **Implement Gradual Rollouts**: Test edge servers before adding to production
7. **Set Up Alerts**: Monitor edge server health and cache performance
8. **Regular Updates**: Keep edge server software up to date

## Security Considerations

1. **Admin Token**: Use strong, unique tokens for each environment
2. **Network Security**: Restrict edge-to-origin communication
3. **TLS Certificates**: Use valid certificates in production
4. **Rate Limiting**: Configure appropriate limits on edge servers
5. **Access Logs**: Enable and monitor access logs
6. **Regular Audits**: Review edge server configurations periodically

## Performance Optimization

1. **Cache Warming**: Prefetch popular files after deployment
2. **Compression**: Enable compression on edge servers
3. **HTTP/2**: Use HTTP/2 for better performance
4. **Connection Pooling**: Reuse connections to origin
5. **Async I/O**: Edge servers use async I/O for high concurrency

## API Reference

See [API.md](API.md) for complete API documentation of edge-related endpoints.

## Support

For issues or questions:
- Check logs: `journalctl -u cdn-edge -f`
- Review configuration: Verify `.env` settings
- Test connectivity: Ensure edge can reach origin
- Contact support: Include edge ID and logs
