#!/bin/bash

echo "================================"
echo "Edge Server Feature Tests"
echo "================================"
echo ""

# Test 1: Request Coalescing (Thundering Herd Prevention)
echo "TEST 1: Request Coalescing"
echo "Making 10 concurrent requests for uncached file..."
rm -rf edge-cache-test/large.json 2>/dev/null

for i in {1..10}; do
  curl -s http://localhost:8081/media/large.json > /dev/null &
done
wait

echo "✓ Check origin server logs - should show only 1 request, not 10!"
echo ""

# Test 2: Smart Compression  
echo "TEST 2: Smart Compression"
echo "Testing with Accept-Encoding: br, gzip..."
curl -s -H "Accept-Encoding: br, gzip" -v http://localhost:8081/media/large.json 2>&1 | grep -E "(Content-Encoding|content-length)" | head -5
echo ""

# Test 3: Cache Hit
echo "TEST 3: Cache Hit (second request should be instant)"
time curl -s http://localhost:8081/media/test.html > /dev/null
echo ""

# Test 4: Stale-While-Revalidate (would need to wait 1 hour, so just showing concept)
echo "TEST 4: Stale-While-Revalidate"
echo "This feature serves stale content immediately while refreshing in background"
echo "To test: wait >1 hour, make request, get instant response while refresh happens in background"
echo "Current TTL: 1 hour fresh, 2 hour stale-while-revalidate window"
echo ""

echo "================================"
echo "All tests complete!"
echo "================================"
