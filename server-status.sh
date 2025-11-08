#!/bin/bash

# Check CDN server status
# Shows which servers are running and their health

YELLOW='\033[1;33m'
BLUE='\033[0;34m'
GREEN='\033[0;32m'
RED='\033[0;31m'
NC='\033[0m'

echo -e "${YELLOW}=================================${NC}"
echo -e "${YELLOW}   CDN Server Status             ${NC}"
echo -e "${YELLOW}=================================${NC}"
echo ""

# Check Backend
echo -e "${BLUE}Backend Server:${NC}"
BACKEND_PIDS=$(pgrep -f "cargo run|target/.*cdn")
if [ ! -z "$BACKEND_PIDS" ]; then
    echo -e "  Status: ${GREEN}✓ Running${NC}"
    echo -e "  PIDs: $BACKEND_PIDS"

    # Try to check API health
    if curl -s http://127.0.0.1:8080/metrics > /dev/null 2>&1; then
        echo -e "  Health: ${GREEN}✓ Responding${NC}"
        echo -e "  URL: http://127.0.0.1:8080"
    else
        echo -e "  Health: ${RED}✗ Not responding${NC}"
    fi
else
    echo -e "  Status: ${RED}✗ Not running${NC}"
fi

echo ""

# Check Frontend
echo -e "${GREEN}Frontend Server:${NC}"
FRONTEND_PIDS=$(pgrep -f "vite")
if [ ! -z "$FRONTEND_PIDS" ]; then
    echo -e "  Status: ${GREEN}✓ Running${NC}"
    echo -e "  PIDs: $FRONTEND_PIDS"

    # Try to check frontend health
    if curl -s http://localhost:5173 > /dev/null 2>&1; then
        echo -e "  Health: ${GREEN}✓ Responding${NC}"
        echo -e "  URL: http://localhost:5173"
    else
        echo -e "  Health: ${RED}✗ Not responding${NC}"
    fi
else
    echo -e "  Status: ${RED}✗ Not running${NC}"
fi

echo ""

# Check database connection (if backend is running)
if [ ! -z "$BACKEND_PIDS" ]; then
    echo -e "${YELLOW}Database:${NC}"
    if [ -f "cdn/.env" ]; then
        source cdn/.env
        if psql "$DATABASE_URL" -c "SELECT 1" > /dev/null 2>&1; then
            echo -e "  Status: ${GREEN}✓ Connected${NC}"
        else
            echo -e "  Status: ${RED}✗ Cannot connect${NC}"
        fi
    else
        echo -e "  Status: ${YELLOW}⚠ Cannot check (no .env)${NC}"
    fi
    echo ""
fi

# Show cache stats if backend is running
if [ ! -z "$BACKEND_PIDS" ] && curl -s http://127.0.0.1:8080/admin/cache-stats > /dev/null 2>&1; then
    echo -e "${YELLOW}Cache Statistics:${NC}"
    curl -s http://127.0.0.1:8080/admin/cache-stats | jq '.' 2>/dev/null || curl -s http://127.0.0.1:8080/admin/cache-stats
    echo ""
fi

# Show quick links
echo -e "${YELLOW}Quick Links:${NC}"
if [ ! -z "$FRONTEND_PIDS" ]; then
    echo -e "  Frontend:  http://localhost:5173"
fi
if [ ! -z "$BACKEND_PIDS" ]; then
    echo -e "  Backend:   http://127.0.0.1:8080"
    echo -e "  Metrics:   http://127.0.0.1:8080/metrics"
    echo -e "  Cache:     http://127.0.0.1:8080/admin/cache-stats"
fi

echo -e "${YELLOW}=================================${NC}"
