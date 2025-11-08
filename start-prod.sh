#!/bin/bash

# CDN Production Server Startup Script
# Starts the backend server in production mode

set -e

# Colors for output
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m' # No Color

BACKEND_PID=""

# Cleanup function
cleanup() {
    echo ""
    echo -e "${YELLOW}Shutting down server...${NC}"

    if [ ! -z "$BACKEND_PID" ]; then
        echo -e "${BLUE}[Backend]${NC} Stopping server (PID: $BACKEND_PID)"
        kill $BACKEND_PID 2>/dev/null || true
    fi

    sleep 1

    if [ ! -z "$BACKEND_PID" ]; then
        kill -9 $BACKEND_PID 2>/dev/null || true
    fi

    echo -e "${YELLOW}Server stopped.${NC}"
    exit 0
}

trap cleanup SIGINT SIGTERM

echo -e "${YELLOW}=================================${NC}"
echo -e "${YELLOW}   CDN Production Server         ${NC}"
echo -e "${YELLOW}=================================${NC}"
echo ""

# Check if .env exists
if [ ! -f "cdn/.env" ]; then
    echo -e "${RED}Error: cdn/.env file not found!${NC}"
    exit 1
fi

# Check if JWT secrets are set
if ! grep -q "^JWT_ACCESS_SECRET=" cdn/.env || ! grep -q "^JWT_REFRESH_SECRET=" cdn/.env; then
    echo -e "${RED}Error: JWT secrets not configured in cdn/.env${NC}"
    echo -e "${YELLOW}Run the following commands to generate secrets:${NC}"
    echo -e "  openssl rand -base64 32  # for JWT_ACCESS_SECRET"
    echo -e "  openssl rand -base64 32  # for JWT_REFRESH_SECRET"
    exit 1
fi

# Build the backend
echo -e "${BLUE}[Build]${NC} Building production backend..."
cd cdn
cargo build --release

if [ $? -ne 0 ]; then
    echo -e "${RED}Build failed!${NC}"
    exit 1
fi

echo -e "${BLUE}[Build]${NC} Build successful!"
echo ""

# Start the server
echo -e "${BLUE}[Server]${NC} Starting production server on http://127.0.0.1:8080"
echo -e "${YELLOW}Press Ctrl+C to stop the server${NC}"
echo ""

./target/release/cdn &
BACKEND_PID=$!

echo -e "${BLUE}[Server]${NC} PID: $BACKEND_PID"
echo ""
echo -e "${YELLOW}=================================${NC}"
echo -e "${BLUE}API:${NC}      http://127.0.0.1:8080"
echo -e "${YELLOW}Metrics:${NC}  http://127.0.0.1:8080/metrics"
echo -e "${YELLOW}Cache:${NC}    http://127.0.0.1:8080/admin/cache-stats"
echo -e "${YELLOW}=================================${NC}"
echo ""

# Wait for the process
wait $BACKEND_PID
