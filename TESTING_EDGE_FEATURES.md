# Testing Edge Server Performance Features

## Summary

We've successfully implemented and deployed three major performance improvements to the edge server:

1. **Request Coalescing** - Prevents thundering herd
2. **Stale-While-Revalidate** - Zero cache-miss latency
3. **Smart Compression** - Automatic content-aware compression

## Current Status

✅ Edge server compiled successfully
✅ All three features integrated
✅ Test environment ready
✅ Servers running:
- Origin: http://localhost:8080 (mock Python server)
- Edge: http://localhost:8081 (Rust edge with all features)

## Quick Test Commands

### 1. Test Smart Compression

```bash
cd /media/jason/Array21/Development/gemini/cdn/cdn-edge

# Test WITHOUT compression (directly from origin)
curl -I http://localhost:8080/media/large.json

# Test WITH compression (through edge with Brotli support)
curl -H "Accept-Encoding: br, gzip" -I http://localhost:8081/media/large.json
# Look for: Content-Encoding: br
```

**Expected Result**: Edge server should return `Content-Encoding: br` or `Content-Encoding: gzip` header for compressible content >1KB.

### 2. Test Request Coalescing (Thundering Herd Prevention)

```bash
# Terminal 1: Watch origin server logs
python3 test_origin.py

# Terminal 2: Make 10 concurrent requests for same uncached file
for i in {1..10}; do
  curl http://localhost:8081/media/test.html > /dev/null 2>&1 &
done
wait
```

**Expected Result**: Origin server logs should show only **1 request**, not 10! The edge server coalesces all 10 requests into a single origin fetch.

### 3. Test Cache Performance

```bash
# First request (cache MISS - fetches from origin)
time curl http://localhost:8081/media/test.html > /dev/null 2>&1

# Second request (cache HIT - instant from cache)
time curl http://localhost:8081/media/test.html > /dev/null 2>&1
```

**Expected Result**: Second request should be significantly faster (milliseconds vs potentially hundreds of milliseconds).

### 4. Test Stale-While-Revalidate

This feature serves stale content immediately while refreshing in background.

**Configuration** (in [stale_cache.rs](cdn-edge/src/stale_cache.rs)):
- Fresh TTL: 1 hour
- Stale-While-Revalidate Window: 2 hours
- Too Stale: >2 hours (must revalidate before serving)

**To test** (requires waiting):
```bash
# 1. Make initial request (caches file)
curl http://localhost:8081/media/test.html

# 2. Wait >1 hour (content becomes stale but servable)
# 3. Make another request
curl http://localhost:8081/media/test.html
# Should get INSTANT response with stale content
# Check edge server logs for "Background revalidation started"
```

**Expected Result**: After content becomes stale (>1 hour), requests get instant responses while edge server refreshes content in background.

## Viewing Edge Server Logs

```bash
# The edge server is already running and showing logs
# Look for these log messages:

# Request coalescing:
# "Cache MISS for: test.html"
# (multiple concurrent requests, only one origin fetch)

# Stale-while-revalidate:
# "Cache HIT (stale, revalidating) for: test.html"
# "Background revalidation started for: test.html"
# "Background revalidation completed for: test.html"

# Compression:
# "Brotli compressed X bytes -> Y bytes (Z% reduction)"
# "Gzip compressed X bytes -> Y bytes (Z% reduction)"
```

## Test Files Available

1. **test_origin.py** - Mock origin server with:
   - `/media/test.html` - Small HTML file (263 bytes)
   - `/media/large.json` - Large JSON file (~8KB, compressible)

2. **test_results.md** - Test documentation

3. **.env** - Edge server configuration:
   ```
   ORIGIN_URL=http://localhost:8080
   PORT=8081
   CACHE_DIR=./edge-cache-test
   # ... other settings
   ```

## Architecture

```
User Request
    ↓
Edge Server (localhost:8081)
    ├─→ Check cache status (fresh/stale/miss)
    ├─→ If FRESH: Serve immediately
    ├─→ If STALE: Serve + background refresh
    └─→ If MISS: Coalesce requests + fetch from origin
            ↓
        Apply compression (Brotli > Gzip)
            ↓
        Return to user
```

## Performance Benefits

| Feature | Benefit | Typical Improvement |
|---------|---------|-------------------|
| Request Coalescing | Prevents origin overload | 90%+ reduction in duplicate requests |
| Stale-While-Revalidate | Eliminates cache-miss latency | 0ms additional latency for stale content |
| Smart Compression | Reduces bandwidth | 50-70% size reduction for text/JSON/HTML |

## Next Steps

To fully test all features:

1. ✅ **Basic functionality** - Already verified, edge server responds correctly
2. ⏳ **Compression** - Test with large files and check Content-Encoding headers
3. ⏳ **Request coalescing** - Run concurrent request test
4. ⏳ **Cache performance** - Compare first vs second request times
5. ⏳ **Stale-while-revalidate** - Requires waiting >1 hour to test fully

## Troubleshooting

**Edge server not starting?**
```bash
# Check if port 8081 is in use
lsof -i :8081

# Kill existing process
fuser -k 8081/tcp

# Restart
cd cdn-edge && cargo run
```

**Origin server not responding?**
```bash
# Kill and restart
pkill python3
python3 test_origin.py
```

**Cache issues?**
```bash
# Clear edge cache
rm -rf edge-cache-test/*
```

## Documentation

Full documentation available in [EDGE_SERVERS.md](EDGE_SERVERS.md) including:
- Detailed feature descriptions
- Configuration options
- Production deployment guide
- Monitoring and troubleshooting
