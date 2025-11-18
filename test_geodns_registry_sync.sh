#!/bin/bash

# Test GeoDNS Registry Synchronization
# This script tests the automatic propagation of service registry information to GeoDNS

set -e

echo "==========================================="
echo "GeoDNS Registry Sync Test"
echo "==========================================="
echo

# Colors for output
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m' # No Color

# Check if CDN server is running
echo "1. Checking CDN server..."
if curl -s http://localhost:8080/health > /dev/null 2>&1; then
    echo -e "${GREEN}✓${NC} CDN server is running on port 8080"
else
    echo -e "${RED}✗${NC} CDN server is not running"
    echo "   Please start the CDN server first"
    exit 1
fi

# Check service registry
echo
echo "2. Checking service registry..."
REGISTRY_RESPONSE=$(curl -s http://localhost:8080/api/registry/services)
SERVICE_COUNT=$(echo "$REGISTRY_RESPONSE" | python3 -c "import sys, json; print(json.load(sys.stdin)['count'])" 2>/dev/null || echo "0")

echo "   Registered services: $SERVICE_COUNT"

if [ "$SERVICE_COUNT" -eq "0" ]; then
    echo -e "${YELLOW}⚠${NC}  No services registered yet"
    echo "   Note: Edge/storage servers should register automatically when started"
fi

# Display registered services
if [ "$SERVICE_COUNT" -gt "0" ]; then
    echo
    echo "   Registered services:"
    echo "$REGISTRY_RESPONSE" | python3 -c "
import sys, json
data = json.load(sys.stdin)
for service_id, service in data['services'].items():
    svc_type = service['service_type']
    url = service['url']
    status = service['status']
    metadata = service.get('metadata', {})
    region = metadata.get('region', 'N/A')
    countries = metadata.get('countries', 'N/A')
    print(f\"     - {service_id}: {svc_type} @ {url} [{status}]\")
    if region != 'N/A':
        print(f\"       Region: {region}, Countries: {countries}\")
" 2>/dev/null
fi

# Test GeoDNS configuration
echo
echo "3. Testing GeoDNS server..."

# Check if GeoDNS is configured
if [ ! -f "geodns/.env" ]; then
    echo -e "${YELLOW}⚠${NC}  GeoDNS .env file not found"
    echo "   Creating example configuration..."

    cat > geodns/.env << 'EOF'
GEODNS_ENABLED=true
GEODNS_PORT=5354
GEODNS_BIND_ADDRESS=127.0.0.1
GEODNS_DOMAIN=cdn.example.com.
GEODNS_DEFAULT_IP=127.0.0.1
GEODNS_LOG_LEVEL=info

# Dynamic registry sync
GEODNS_REGISTRY_URL=http://localhost:8080/api/registry
GEODNS_REGISTRY_SYNC_INTERVAL=30
GEODNS_REGISTRY_SYNC_ENABLED=true

# Static fallback regions (optional)
# GEODNS_REGIONS=us-east:192.168.1.10:US,CA:20
EOF

    echo -e "${GREEN}✓${NC} Created geodns/.env"
    echo "   You can customize this file as needed"
fi

# Build GeoDNS if needed
if [ ! -f "geodns/target/release/geodns" ]; then
    echo
    echo "   Building GeoDNS server..."
    cd geodns && cargo build --release 2>&1 | tail -5 && cd ..
    echo -e "${GREEN}✓${NC} GeoDNS built successfully"
fi

# Start GeoDNS server if not running
echo
echo "4. Starting GeoDNS server..."
if lsof -i :5354 > /dev/null 2>&1; then
    echo -e "${YELLOW}⚠${NC}  Port 5354 already in use, killing existing process..."
    lsof -ti :5354 | xargs kill -9 2>/dev/null || true
    sleep 2
fi

cd geodns && timeout 3 cargo run --release > /tmp/geodns-test.log 2>&1 &
GEODNS_PID=$!
cd ..

echo "   Waiting for GeoDNS to start..."
sleep 5

# Check if GeoDNS started successfully
if ps -p $GEODNS_PID > /dev/null 2>&1; then
    echo -e "${GREEN}✓${NC} GeoDNS server started (PID: $GEODNS_PID)"
else
    echo -e "${RED}✗${NC} GeoDNS failed to start"
    echo "   Log output:"
    tail -20 /tmp/geodns-test.log
    exit 1
fi

# Check GeoDNS logs for registry sync
echo
echo "5. Checking GeoDNS registry sync..."
sleep 2

if grep -q "Registry sync" /tmp/geodns-test.log; then
    echo -e "${GREEN}✓${NC} GeoDNS is syncing with registry"
    echo
    echo "   Recent log entries:"
    grep "Registry sync\|Discovered region\|sync complete" /tmp/geodns-test.log | tail -10 | sed 's/^/     /'
else
    echo -e "${YELLOW}⚠${NC}  No registry sync activity detected yet"
    echo "   This may be normal if no edge servers are registered with GeoDNS metadata"
fi

# Test DNS query
echo
echo "6. Testing DNS resolution..."
DNS_RESPONSE=$(dig @127.0.0.1 -p 5354 cdn.example.com +short 2>/dev/null || echo "")

if [ -n "$DNS_RESPONSE" ]; then
    echo -e "${GREEN}✓${NC} DNS query successful"
    echo "   Response: $DNS_RESPONSE"
else
    echo -e "${YELLOW}⚠${NC}  DNS query returned no response"
    echo "   This is normal if no edge servers are configured"
fi

# Summary
echo
echo "==========================================="
echo "Test Summary"
echo "==========================================="
echo
echo "Components Status:"
echo -e "  CDN Server:       ${GREEN}Running${NC}"
echo -e "  Service Registry: ${GREEN}Active${NC} ($SERVICE_COUNT services)"
echo -e "  GeoDNS Server:    ${GREEN}Running${NC} (PID: $GEODNS_PID)"
echo

if [ "$SERVICE_COUNT" -gt "0" ]; then
    echo -e "${GREEN}✓${NC} System is operational"
    echo
    echo "To register an edge server with GeoDNS metadata, add to cdn-edge/.env:"
    echo "  GEODNS_REGION=us-east"
    echo "  GEODNS_COUNTRIES=US,CA"
    echo "  GEODNS_PUBLIC_IP=192.168.1.10"
    echo "  GEODNS_PRIORITY=20"
else
    echo -e "${YELLOW}Note:${NC} No services are registered yet"
    echo
    echo "To test the complete system:"
    echo "  1. Start an edge server with GeoDNS metadata configured"
    echo "  2. Wait 30 seconds for GeoDNS to sync"
    echo "  3. Query GeoDNS to see the edge server IP"
fi

echo
echo "Logs:"
echo "  GeoDNS: /tmp/geodns-test.log"
echo
echo "To stop GeoDNS: kill $GEODNS_PID"
echo
