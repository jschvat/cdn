#!/bin/bash

# Stop all CDN servers
# Useful if servers were started in background or if Ctrl+C didn't work

YELLOW='\033[1;33m'
BLUE='\033[0;34m'
GREEN='\033[0;32m'
NC='\033[0m'

echo -e "${YELLOW}Stopping all CDN servers...${NC}"

# Stop Rust backend (searches for the cargo run or cdn binary)
BACKEND_PIDS=$(pgrep -f "cargo run|target/.*cdn" | tr '\n' ' ')
if [ ! -z "$BACKEND_PIDS" ]; then
    echo -e "${BLUE}[Backend]${NC} Found PIDs: $BACKEND_PIDS"
    kill $BACKEND_PIDS 2>/dev/null || true
    sleep 1
    # Force kill if still running
    kill -9 $BACKEND_PIDS 2>/dev/null || true
    echo -e "${BLUE}[Backend]${NC} Stopped"
else
    echo -e "${BLUE}[Backend]${NC} Not running"
fi

# Stop frontend dev server (searches for vite)
FRONTEND_PIDS=$(pgrep -f "vite" | tr '\n' ' ')
if [ ! -z "$FRONTEND_PIDS" ]; then
    echo -e "${GREEN}[Frontend]${NC} Found PIDs: $FRONTEND_PIDS"
    kill $FRONTEND_PIDS 2>/dev/null || true
    sleep 1
    kill -9 $FRONTEND_PIDS 2>/dev/null || true
    echo -e "${GREEN}[Frontend]${NC} Stopped"
else
    echo -e "${GREEN}[Frontend]${NC} Not running"
fi

echo -e "${YELLOW}All servers stopped.${NC}"
