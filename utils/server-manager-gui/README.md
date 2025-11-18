# Server Manager GUI

A modern web-based graphical interface for managing all CDN services. This provides an easy-to-use dashboard for monitoring and controlling the Backend API, Frontend, Edge Servers, and Storage Nodes.

![Server Manager GUI](screenshot.png)

## Features

### 🎯 Service Management
- **Visual Status Dashboard** - See all services at a glance with color-coded status indicators
- **One-Click Controls** - Start, stop, and restart services with a single click
- **Real-Time Health Monitoring** - Live health checks via HTTP endpoints
- **Auto-Refresh** - Automatically updates status every 5 seconds (toggleable)

### 📊 Service Registry
- **Live Registry View** - See all registered edge and storage servers
- **Detailed Metadata** - View service configuration, location, and heartbeat data
- **Health Status** - Real-time health status for each registered service

### 📝 Log Viewer
- **Live Logs** - View recent logs from any service
- **100 Recent Lines** - Shows the last 100 lines of logs
- **Service Selection** - Switch between services easily

### 🎨 Modern Interface
- **Responsive Design** - Works on desktop, tablet, and mobile
- **Dark/Light themed logs** - Easy-to-read log viewer with syntax highlighting
- **Toast Notifications** - Non-intrusive success/error messages
- **Clean, Modern UI** - Built with modern CSS and JavaScript

## Quick Start

### Using the Launcher Script (Recommended)

From the CDN root directory:

```bash
./server-manager-gui.sh
```

Then open your browser to: **http://127.0.0.1:7001**

### Manual Start

```bash
cd /media/jason/Array21/Development/gemini/cdn/utils/server-manager-gui
cargo build --release
./target/release/server-manager-gui
```

## Usage

### Services Tab

The main dashboard shows all services with:

- **Service Name** - Backend API, Frontend, Edge Server, Storage Server
- **Status Badge** - Running (green) or Stopped (gray)
- **Port** - The port the service is listening on
- **PID** - Process ID of the running service
- **Health** - Health check status (Healthy, Running, Stopped, Unreachable)
- **Action Buttons**:
  - **▶ Start** - Start a stopped service
  - **🔄 Restart** - Restart a running service
  - **⏹ Stop** - Stop a running service

### Registry Tab

Shows all services registered with the CDN's service discovery system:

- **Service ID** - Unique identifier (hostname:port)
- **Type** - Service type (edge, storage)
- **URL** - Full service URL
- **Port** - Service port
- **Status** - Health status
- **Last Heartbeat** - Timestamp of last heartbeat
- **Metadata** - Service-specific metadata (location, cache dir, storage dir, etc.)

### Logs Tab

View recent logs from any service:

1. Select a service from the dropdown
2. Click "Refresh Logs"
3. View the last 100 lines of logs in the viewer

Logs are stored in `/tmp/<service>.log`

## Architecture

### Backend (Rust)

- **Framework**: Actix-web
- **Port**: 7001
- **Static Files**: Serves HTML/CSS/JS from `./static` directory
- **API Endpoints**:
  - `GET /api/status` - Get status of all services
  - `GET /api/registry` - Get service registry
  - `POST /api/start` - Start a service
  - `POST /api/stop` - Stop a service
  - `POST /api/restart` - Restart a service
  - `GET /api/logs/{service}` - Get logs for a service

### Frontend (Vanilla JS)

- **No Framework** - Pure HTML, CSS, and JavaScript
- **Auto-Refresh** - Polls status every 5 seconds (configurable)
- **Responsive** - Mobile-friendly design
- **Accessibility** - Keyboard navigation and screen reader support

## Configuration

### Port

The GUI runs on port **7001** by default. To change:

Edit `src/main.rs`:
```rust
.bind(("127.0.0.1", 7001))?  // Change port here
```

Then rebuild:
```bash
cargo build --release
```

### CDN API URL

The GUI connects to the main CDN API at `http://127.0.0.1:8080`. To change:

Edit `src/main.rs`:
```rust
api_url: "http://127.0.0.1:8080".to_string(),  // Change here
```

### Auto-Refresh Interval

Default is 5 seconds. To change, edit `static/script.js`:

```javascript
autoRefreshInterval = setInterval(() => {
    loadServices();
    loadRegistry();
}, 5000);  // Change interval here (milliseconds)
```

## File Structure

```
server-manager-gui/
├── Cargo.toml              # Rust dependencies
├── src/
│   └── main.rs            # Backend web server
├── static/
│   ├── index.html         # Main HTML page
│   ├── style.css          # Styling
│   └── script.js          # Frontend logic
└── README.md              # This file
```

## API Reference

### GET /api/status

Returns array of service status objects:

```json
[
  {
    "name": "Backend API",
    "service_key": "backend",
    "running": true,
    "pid": 12345,
    "port": 8080,
    "binary_path": "/path/to/cdn",
    "health": "Healthy"
  }
]
```

### GET /api/registry

Returns service registry:

```json
{
  "services": {
    "hostname:port": {
      "service_type": "edge",
      "url": "http://hostname:port",
      "hostname": "hostname",
      "port": 8081,
      "status": "Healthy",
      "last_heartbeat": "2025-01-15T12:00:00Z",
      "metadata": {
        "edge_id": "edge-1",
        "location": "40.7128,-74.0060"
      }
    }
  },
  "count": 1
}
```

### POST /api/start

Start a service:

```json
{
  "service": "backend"  // backend, frontend, edge, or storage
}
```

Response:
```json
{
  "success": true,
  "message": "Backend API started successfully"
}
```

### POST /api/stop

Stop a service (same format as start).

### POST /api/restart

Restart a service (same format as start).

### GET /api/logs/{service}

Get recent logs:

```json
{
  "logs": "log line 1\nlog line 2\n..."
}
```

## Troubleshooting

### GUI won't start - Port already in use

Check what's using port 7001:
```bash
lsof -i :7001
```

Kill the process:
```bash
kill <PID>
```

Or change the port in `src/main.rs`.

### Can't connect to services

Make sure the main CDN API is running on port 8080:
```bash
../../server-manager.sh status
```

If not, start it:
```bash
../../server-manager.sh start backend
```

### Services won't start from GUI

Check the GUI logs:
```bash
tail -f /tmp/gui.log
```

Check service logs:
```bash
tail -f /tmp/backend.log
tail -f /tmp/frontend.log
tail -f /tmp/edge.log
tail -f /tmp/storage.log
```

### Registry shows no services

The service registry is in-memory. If the backend was restarted, edge and storage servers need to re-register.

Restart them to re-register:
```bash
../../server-manager.sh restart edge
../../server-manager.sh restart storage
```

Wait 30 seconds for heartbeats, then refresh the Registry tab.

## Development

### Building

```bash
cargo build --release
```

### Running in Development

```bash
cargo run
```

### Making Changes

1. **Backend changes**: Edit `src/main.rs`, rebuild, restart
2. **Frontend changes**: Edit files in `static/`, refresh browser (no rebuild needed)

### Adding New Features

To add a new API endpoint:

1. Add route in `main.rs`:
   ```rust
   .route("/api/myendpoint", web::get().to(my_handler))
   ```

2. Add handler function:
   ```rust
   async fn my_handler() -> impl Responder {
       HttpResponse::Ok().json(...)
   }
   ```

3. Add frontend code in `static/script.js`

## Security Notes

⚠️ **This GUI is for local development only!**

- Binds to `127.0.0.1` (localhost only)
- No authentication
- No HTTPS
- Process control has sudo-like privileges

**Do not expose this to the internet or use in production!**

For production use:
- Add authentication (JWT, sessions, etc.)
- Add HTTPS
- Restrict process control
- Use proper permissions
- Run behind a reverse proxy

## License

Same as the parent CDN project.

## Support

For issues or questions, see the main CDN repository documentation.
