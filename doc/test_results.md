# Edge Server Performance Tests

## Setup
- Origin Server: http://localhost:8080 (Python mock server)
- Edge Server: http://localhost:8081 (Rust CDN edge with performance improvements)
- Features Being Tested:
  1. Request Coalescing (Thundering Herd Prevention)
  2. Stale-While-Revalidate (Zero Cache-Miss Latency)
  3. Smart Compression (Brotli/Gzip)

## Test Results

### Test 1: Basic Connectivity
```bash
curl -v http://localhost:8081/media/test.html
```

### Test 2: Smart Compression
```bash
# Test without compression header
curl -I http://localhost:8081/media/large.json

# Test with Brotli support
curl -H "Accept-Encoding: br, gzip" -I http://localhost:8081/media/large.json
```

### Test 3: Request Coalescing
```bash
# Make 10 concurrent requests and check origin logs
# Origin should only receive 1 request
for i in {1..10}; do curl -s http://localhost:8081/media/new-file.json > /dev/null & done
wait
```

### Test 4: Cache Performance
```bash
# First request (cache miss)
time curl -s http://localhost:8081/media/test.html > /dev/null

# Second request (cache hit - should be instant)
time curl -s http://localhost:8081/media/test.html > /dev/null
```

## Running Tests
1. Ensure origin server is running: `python3 test_origin.py`
2. Ensure edge server is running: `cargo run` (in cdn-edge directory)
3. Run individual curl commands above or use the test script
