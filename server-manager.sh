#!/bin/bash
# Server Manager Convenience Script
# This script provides easy access to the CDN server management tool

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MANAGER_BIN="$SCRIPT_DIR/utils/server-manager/target/release/server-manager"

# Check if the binary exists, if not, try to build it
if [ ! -f "$MANAGER_BIN" ]; then
    echo "Server manager binary not found. Building..."
    cd "$SCRIPT_DIR/utils/server-manager" && cargo build --release
    if [ $? -ne 0 ]; then
        echo "Failed to build server manager"
        exit 1
    fi
fi

# Execute the server manager with all arguments passed to this script
exec "$MANAGER_BIN" "$@"
