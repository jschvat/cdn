#!/bin/bash
# Server Manager GUI Launcher
# This script starts the web-based GUI for managing CDN services

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GUI_BIN="$SCRIPT_DIR/utils/server-manager-gui/target/release/server-manager-gui"
GUI_DIR="$SCRIPT_DIR/utils/server-manager-gui"

# Check if the binary exists, if not, try to build it
if [ ! -f "$GUI_BIN" ]; then
    echo "Server manager GUI binary not found. Building..."
    cd "$GUI_DIR" && cargo build --release
    if [ $? -ne 0 ]; then
        echo "Failed to build server manager GUI"
        exit 1
    fi
fi

# Check if GUI is already running
if lsof -Pi :7001 -sTCP:LISTEN -t >/dev/null ; then
    echo "⚠️  Server Manager GUI is already running on http://127.0.0.1:7001"
    echo "Open http://127.0.0.1:7001 in your browser"
    exit 0
fi

# Start the GUI
cd "$GUI_DIR"
echo "🚀 Starting Server Manager GUI..."
nohup "$GUI_BIN" > /tmp/gui.log 2>&1 &

sleep 2

# Check if it started successfully
if lsof -Pi :7001 -sTCP:LISTEN -t >/dev/null ; then
    echo "✅ Server Manager GUI is running!"
    echo "📊 Open http://127.0.0.1:7001 in your browser"
    echo "📝 Logs: /tmp/gui.log"
else
    echo "❌ Failed to start Server Manager GUI"
    echo "Check logs: tail -f /tmp/gui.log"
    exit 1
fi
