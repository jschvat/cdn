# CDN Server Manager

A comprehensive command-line tool for managing all CDN services (backend API, frontend, edge servers, and storage nodes).

## Features

- **Status Monitoring**: View running status of all services with PID and port information
- **Health Checks**: Check health status of services via HTTP endpoints
- **Service Registry**: View registered edge and storage servers from the CDN's service registry
- **Process Management**: Start, stop, and restart individual services
- **Bulk Operations**: Start or stop all services at once

## Installation

Build the server manager:

```bash
cd /media/jason/Array21/Development/gemini/cdn/utils/server-manager
cargo build --release
```

Or use the convenience script from the CDN root directory:

```bash
cd /media/jason/Array21/Development/gemini/cdn
./server-manager.sh status
```

## Usage

### Check Status of All Services

```bash
./target/release/server-manager status
```

Output:
```
=== CDN Services Status ===
┌────────────────┬─────────┬─────────┬──────┬─────────────────────────────────┐
│ Service        │ Status  │ PID     │ Port │ Binary Path                     │
├────────────────┼─────────┼─────────┼──────┼─────────────────────────────────┤
│ Backend API    │ Running │ 123456  │ 8080 │ .../cdn/target/release/cdn      │
│ Frontend       │ Running │ 234567  │ 3000 │ /usr/bin/node                   │
│ Edge Server    │ Running │ 345678  │ 8081 │ .../cdn-edge/target/release/... │
│ Storage Server │ Running │ 456789  │ 8083 │ .../cdn-storage/target/...      │
└────────────────┴─────────┴─────────┴──────┴─────────────────────────────────┘
```

### Check Health Status

```bash
./target/release/server-manager health
```

Output:
```
=== Health Status ===
┌────────────────┬─────────┬────────┬─────────────┐
│ Service        │ Process │ Port   │ Health      │
├────────────────┼─────────┼────────┼─────────────┤
│ Backend API    │ Running │ 8080 ✓ │ Healthy     │
│ Frontend       │ Running │ 3000 ✓ │ Running     │
│ Edge Server    │ Running │ 8081 ✓ │ Healthy     │
│ Storage Server │ Running │ 8083 ✓ │ Healthy     │
└────────────────┴─────────┴────────┴─────────────┘
```

### View Service Registry

View all registered edge and storage servers:

```bash
./target/release/server-manager registry
```

Output shows:
- Service ID (hostname:port)
- Service type (edge/storage)
- Full URL
- Port number
- Health status
- Last heartbeat timestamp
- Metadata (edge ID, location, storage directories, etc.)

### Start a Service

```bash
./target/release/server-manager start <service>
```

Available services:
- `backend` - Main CDN API server
- `frontend` - Next.js frontend application
- `edge` - Edge caching server
- `storage` - Storage node server

Example:
```bash
./target/release/server-manager start edge
```

### Stop a Service

```bash
./target/release/server-manager stop <service>
```

Example:
```bash
./target/release/server-manager stop edge
```

### Restart a Service

```bash
./target/release/server-manager restart <service>
```

Example:
```bash
./target/release/server-manager restart backend
```

### Bulk Operations

Start all services:
```bash
./target/release/server-manager start-all
```

Services are started in dependency order:
1. Backend API (8080)
2. Storage Server (8083)
3. Edge Server (8081)
4. Frontend (3000)

Stop all services:
```bash
./target/release/server-manager stop-all
```

Services are stopped in reverse dependency order.

## Service Details

### Backend API (Port 8080)
- **Binary**: `cdn/target/release/cdn`
- **Working Directory**: `cdn/`
- **Logs**: `/tmp/cdn.log`
- **Health Endpoint**: `http://127.0.0.1:8080/health`

### Frontend (Port 3000)
- **Command**: `npm run dev`
- **Working Directory**: `frontend/`
- **Logs**: `/tmp/frontend.log`

### Edge Server (Port 8081)
- **Binary**: `cdn-edge/target/release/cdn-edge`
- **Working Directory**: `cdn-edge/`
- **Logs**: `/tmp/edge.log`
- **Health Endpoint**: `http://127.0.0.1:8081/health`

### Storage Server (Port 8083)
- **Binary**: `cdn-storage/target/release/cdn-storage`
- **Working Directory**: `cdn-storage/`
- **Logs**: `/tmp/storage.log`
- **Health Endpoint**: `http://127.0.0.1:8083/health`

## Viewing Logs

All services log to `/tmp/` directory:

```bash
# Backend logs
tail -f /tmp/cdn.log

# Frontend logs
tail -f /tmp/frontend.log

# Edge server logs
tail -f /tmp/edge.log

# Storage server logs
tail -f /tmp/storage.log
```

## Troubleshooting

### Service won't start

1. Check if the binary exists:
   ```bash
   ls -la /media/jason/Array21/Development/gemini/cdn/cdn/target/release/cdn
   ```

2. Build if necessary:
   ```bash
   cd /media/jason/Array21/Development/gemini/cdn/cdn
   cargo build --release
   ```

3. Check the logs:
   ```bash
   tail -50 /tmp/cdn.log
   ```

### Port already in use

Check what's using the port:
```bash
lsof -i :8080
```

Kill the process:
```bash
kill <PID>
```

Or use the server manager to stop it:
```bash
./target/release/server-manager stop backend
```

### Service shows as running but health check fails

This might indicate:
- Service is starting up (wait a few seconds)
- Service crashed after starting (check logs)
- Port binding issue (check with `lsof -i :<port>`)

### Registry shows no services

This happens when:
- Backend API was restarted (registry is in-memory)
- Edge/storage servers haven't sent heartbeat yet (wait 30 seconds)
- Edge/storage servers aren't running

Restart edge and storage servers to re-register:
```bash
./target/release/server-manager restart edge
./target/release/server-manager restart storage
```

## Environment Variables

The server manager respects the same environment variables as the services. See `ENVIRONMENT_VARIABLES.md` in the CDN root directory for complete documentation.

## Development

The server manager is built with:
- **clap** - Command-line argument parsing
- **reqwest** - HTTP client for health checks and registry queries
- **sysinfo** - Process and system information
- **prettytable-rs** - Formatted table output
- **colored** - Colored terminal output

To modify or extend:

1. Edit `src/main.rs`
2. Rebuild: `cargo build --release`
3. Test changes: `./target/release/server-manager status`

## License

Same as the parent CDN project.
