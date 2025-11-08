#!/bin/bash

# CDN Development Server Startup Script
# Starts both backend (Rust/Actix) and frontend (Vite/React) servers

set -e

# Colors for output
BLUE='\033[0;34m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m' # No Color

# PIDs for cleanup
BACKEND_PID=""
FRONTEND_PID=""

# Cleanup function
cleanup() {
    echo ""
    echo -e "${YELLOW}Shutting down servers...${NC}"

    if [ ! -z "$BACKEND_PID" ]; then
        echo -e "${BLUE}[Backend]${NC} Stopping backend server (PID: $BACKEND_PID)"
        kill $BACKEND_PID 2>/dev/null || true
    fi

    if [ ! -z "$FRONTEND_PID" ]; then
        echo -e "${GREEN}[Frontend]${NC} Stopping frontend server (PID: $FRONTEND_PID)"
        kill $FRONTEND_PID 2>/dev/null || true
    fi

    # Wait a moment for graceful shutdown
    sleep 1

    # Force kill if still running
    if [ ! -z "$BACKEND_PID" ]; then
        kill -9 $BACKEND_PID 2>/dev/null || true
    fi
    if [ ! -z "$FRONTEND_PID" ]; then
        kill -9 $FRONTEND_PID 2>/dev/null || true
    fi

    echo -e "${YELLOW}Servers stopped.${NC}"
    exit 0
}

# Trap Ctrl+C and cleanup
trap cleanup SIGINT SIGTERM

# Header
echo -e "${YELLOW}=================================${NC}"
echo -e "${YELLOW}   CDN Development Environment   ${NC}"
echo -e "${YELLOW}=================================${NC}"
echo ""

# Check if .env exists
if [ ! -f "cdn/.env" ]; then
    echo -e "${RED}Error: cdn/.env file not found!${NC}"
    echo -e "${YELLOW}Please copy .env.example to cdn/.env and configure it.${NC}"
    exit 1
fi

# Check if frontend .env exists (optional)
if [ ! -f "frontend/.env" ]; then
    echo -e "${YELLOW}Note: frontend/.env not found (using defaults)${NC}"
fi

# Start Backend Server
echo -e "${BLUE}[Backend]${NC} Starting Rust/Actix server on http://127.0.0.1:8080"
cd cdn

# Build and start backend in background, prefix output
(cargo run --release 2>&1 | while IFS= read -r line; do
    echo -e "${BLUE}[Backend]${NC} $line"
done) &

BACKEND_PID=$!
echo -e "${BLUE}[Backend]${NC} PID: $BACKEND_PID"
cd ..

# Wait a moment for backend to start
sleep 2

# Start Frontend Server
echo -e "${GREEN}[Frontend]${NC} Starting Vite dev server on http://localhost:5173"
cd frontend

# Start frontend in background, prefix output
(npm run dev 2>&1 | while IFS= read -r line; do
    echo -e "${GREEN}[Frontend]${NC} $line"
done) &

FRONTEND_PID=$!
echo -e "${GREEN}[Frontend]${NC} PID: $FRONTEND_PID"
cd ..

echo ""
echo -e "${YELLOW}=================================${NC}"
echo -e "${YELLOW}   Servers Running               ${NC}"
echo -e "${YELLOW}=================================${NC}"
echo -e "${BLUE}Backend:${NC}  http://127.0.0.1:8080"
echo -e "${GREEN}Frontend:${NC} http://localhost:5173"
echo -e "${YELLOW}Metrics:${NC}  http://127.0.0.1:8080/metrics"
echo -e "${YELLOW}Cache:${NC}    http://127.0.0.1:8080/admin/cache-stats"
echo ""
echo -e "${YELLOW}Press Ctrl+C to stop both servers${NC}"
echo -e "${YELLOW}=================================${NC}"
echo ""

# Wait for both processes
wait $BACKEND_PID $FRONTEND_PID
