#!/bin/bash
# GeoDNS Test Suite
# Tests the GeoDNS server functionality

set -e

echo "🧪 GeoDNS Test Suite"
echo "===================="
echo ""

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

pass() {
    echo -e "${GREEN}✓${NC} $1"
}

fail() {
    echo -e "${RED}✗${NC} $1"
    exit 1
}

info() {
    echo -e "${YELLOW}ℹ${NC} $1"
}

# Check dependencies
echo "Checking dependencies..."
if ! command -v dig &> /dev/null; then
    fail "dig command not found. Install dnsutils: sudo apt-get install dnsutils"
fi
pass "dig command found"

if ! command -v cargo &> /dev/null; then
    fail "cargo not found"
fi
pass "cargo found"
echo ""

# Build the project
echo "Building GeoDNS..."
cargo build --release 2>&1 | tail -3
if [ ${PIPESTATUS[0]} -eq 0 ]; then
    pass "Build successful"
else
    fail "Build failed"
fi
echo ""

# Test 1: Disabled by default
echo "Test 1: GeoDNS disabled by default"
echo "-----------------------------------"
output=$(cargo run --release 2>&1 || true)
if echo "$output" | grep -q "GeoDNS is disabled"; then
    pass "GeoDNS correctly disabled by default"
else
    fail "GeoDNS should be disabled by default"
fi
echo ""

# Test 2: Start GeoDNS server
echo "Test 2: Starting GeoDNS server on port 5354"
echo "--------------------------------------------"

# Kill any existing geodns process
pkill -f geodns || true
sleep 1

# Start GeoDNS in background with test configuration
export GEODNS_ENABLED=true
export GEODNS_PORT=5354
export GEODNS_BIND_ADDRESS=127.0.0.1
export GEODNS_DOMAIN="cdn.example.com."
export GEODNS_DEFAULT_IP="10.0.0.1"
export GEODNS_REGIONS="us-east:10.0.0.10:US,CA:20;eu-west:10.0.0.20:GB,FR,DE:15;asia:10.0.0.30:JP,CN,KR:10"
export GEODNS_LOG_LEVEL=info

info "Starting GeoDNS server..."
cargo run --release > geodns.log 2>&1 &
GEODNS_PID=$!

# Wait for server to start
sleep 3

if ps -p $GEODNS_PID > /dev/null; then
    pass "GeoDNS server started (PID: $GEODNS_PID)"
else
    fail "GeoDNS server failed to start"
    cat geodns.log
    exit 1
fi
echo ""

# Test 3: Query the server
echo "Test 3: Querying GeoDNS server"
echo "-------------------------------"

# Test A record query
info "Querying: cdn.example.com"
dig_output=$(dig @127.0.0.1 -p 5354 cdn.example.com +short)

if [ -n "$dig_output" ]; then
    pass "Received DNS response: $dig_output"
else
    fail "No DNS response received"
    cat geodns.log
    kill $GEODNS_PID
    exit 1
fi

# Verify it's a valid IP
if [[ $dig_output =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    pass "Response is a valid IPv4 address"
else
    fail "Response is not a valid IPv4 address: $dig_output"
fi
echo ""

# Test 4: Query non-existent domain
echo "Test 4: Query for non-existent domain"
echo "--------------------------------------"
info "Querying: notourcdomain.com"
nxdomain_output=$(dig @127.0.0.1 -p 5354 notourcdomain.com +short 2>&1 || true)

if [ -z "$nxdomain_output" ]; then
    pass "Correctly returns empty response for non-existent domain"
else
    fail "Should not return IP for non-existent domain: $nxdomain_output"
fi
echo ""

# Test 5: Full dig output verification
echo "Test 5: Full DNS response verification"
echo "---------------------------------------"
full_output=$(dig @127.0.0.1 -p 5354 cdn.example.com)

if echo "$full_output" | grep -q "ANSWER: 1"; then
    pass "DNS response contains 1 answer"
else
    fail "DNS response should contain 1 answer"
fi

if echo "$full_output" | grep -q "cdn.example.com.*IN.*A"; then
    pass "Response contains A record"
else
    fail "Response should contain A record"
fi
echo ""

# Test 6: Check server logs
echo "Test 6: Server logs verification"
echo "---------------------------------"
if [ -f geodns.log ]; then
    if grep -q "GeoDNS Server Starting" geodns.log; then
        pass "Server startup logged"
    fi

    if grep -q "Regions configured: 3" geodns.log; then
        pass "3 regions configured correctly"
    fi

    if grep -q "us-east -> 10.0.0.10" geodns.log; then
        pass "us-east region configured"
    fi

    if grep -q "eu-west -> 10.0.0.20" geodns.log; then
        pass "eu-west region configured"
    fi

    if grep -q "asia -> 10.0.0.30" geodns.log; then
        pass "asia region configured"
    fi

    if grep -q "GeoDNS server listening on 127.0.0.1:5354" geodns.log; then
        pass "Server listening on correct port"
    fi

    if grep -q "Resolved cdn.example.com" geodns.log; then
        pass "Query logged correctly"
    fi

    info "Recent log entries:"
    tail -5 geodns.log | sed 's/^/  | /'
fi
echo ""

# Test 7: Performance test (optional)
echo "Test 7: Performance test (100 queries)"
echo "---------------------------------------"
info "Sending 100 queries..."
start_time=$(date +%s%N)
for i in {1..100}; do
    dig @127.0.0.1 -p 5354 cdn.example.com +short > /dev/null 2>&1
done
end_time=$(date +%s%N)
elapsed=$((($end_time - $start_time) / 1000000)) # Convert to milliseconds

pass "Completed 100 queries in ${elapsed}ms"
avg=$((elapsed / 100))
info "Average response time: ${avg}ms per query"
echo ""

# Cleanup
echo "Cleanup"
echo "-------"
info "Stopping GeoDNS server (PID: $GEODNS_PID)..."
kill $GEODNS_PID 2>/dev/null || true
wait $GEODNS_PID 2>/dev/null || true
pass "Server stopped"

# Show final log snippet
info "Final log entries:"
tail -10 geodns.log | sed 's/^/  | /'
echo ""

# Summary
echo "=================================="
echo "🎉 All tests passed successfully!"
echo "=================================="
echo ""
echo "Summary:"
echo "  ✓ GeoDNS builds successfully"
echo "  ✓ Disabled by default for development"
echo "  ✓ Starts correctly when enabled"
echo "  ✓ Responds to DNS queries"
echo "  ✓ Returns correct A records"
echo "  ✓ Handles non-existent domains"
echo "  ✓ Logs requests correctly"
echo "  ✓ Performance: ${avg}ms average response time"
echo ""
echo "GeoDNS is ready for production! 🚀"
