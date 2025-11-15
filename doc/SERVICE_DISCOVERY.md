# Service Discovery and Announcement System

This CDN system includes an automatic service discovery feature that allows edge and storage servers to announce themselves to the main CDN server and send regular heartbeats.

## Overview

The service discovery system consists of three components:

1. **Service Registry** (Main CDN Server) - Maintains a registry of all active edge and storage servers
2. **Service Announcer** (Edge/Storage Servers) - Automatically registers and sends heartbeats to the registry
3. **Discovery API** - REST API for querying available servers

## Architecture

```
┌─────────────┐     Register/Heartbeat      ┌──────────────────┐
│   Storage   │────────────────────────────>│                  │
│   Server    │                              │   Main CDN       │
└─────────────┘                              │   (Registry)     │
                                              │                  │
┌─────────────┐     Register/Heartbeat      │   Port: 8080     │
│    Edge     │────────────────────────────>│                  │
│   Server    │                              └──────────────────┘
└─────────────┘                                       │
                                                       │
                                                       v
┌─────────────┐         Query Services        ┌──────────────┐
│  Frontend   │<──────────────────────────────│   API        │
│  Dashboard  │                                │  /api/       │
└─────────────┘                                │  registry    │
                                                └──────────────┘
```

## Features

- **Automatic Registration**: Servers automatically register with the main CDN on startup
- **Health Monitoring**: Servers send heartbeats every 10 seconds
- **Automatic Re-registration**: If a server misses heartbeats, it automatically re-registers
- **Status Tracking**: Servers are marked as Healthy, Degraded, or Unhealthy based on heartbeat status
- **Metadata Support**: Servers can include custom metadata (storage paths, geo-location, etc.)
- **REST API**: Query available servers via HTTP endpoints

## Configuration

### Main CDN Server (Registry)

No additional configuration needed. The registry is automatically initialized on startup.

### Storage Server

Add to your `.env` file:

```bash
# Service Discovery Configuration
REGISTRY_URL=http://localhost:8080
HOSTNAME=storage-01.example.com  # Optional, auto-detected if not set
```

### Edge Server

Add to your `.env` file:

```bash
# Service Discovery Configuration
REGISTRY_URL=http://localhost:8080
HOSTNAME=edge-01.example.com  # Optional, auto-detected if not set
```

## API Endpoints

All endpoints are under `/api/registry`:

### Register a Service

```http
POST /api/registry/register
Content-Type: application/json

{
  "service_type": "Storage" | "Edge",
  "url": "http://storage-01:8082",
  "hostname": "storage-01",
  "port": 8082,
  "metadata": {
    "storage_dir": "/data/storage",
    "tls_enabled": "true"
  }
}
```

Response:
```json
{
  "success": true,
  "service_id": "storage-01:8082",
  "message": "Service registered successfully"
}
```

### Send Heartbeat

```http
POST /api/registry/heartbeat
Content-Type: application/json

{
  "service_id": "storage-01:8082"
}
```

Response:
```json
{
  "success": true,
  "message": "Heartbeat recorded"
}
```

### Get All Services

```http
GET /api/registry/services
```

Response:
```json
{
  "services": {
    "storage-01:8082": {
      "service_type": "Storage",
      "url": "http://storage-01:8082",
      "hostname": "storage-01",
      "port": 8082,
      "status": "Healthy",
      "last_heartbeat": "2025-11-14T12:00:00Z",
      "metadata": {
        "storage_dir": "/data/storage"
      }
    },
    "edge-01:8081": {
      "service_type": "Edge",
      "url": "http://edge-01:8081",
      "hostname": "edge-01",
      "port": 8081,
      "status": "Healthy",
      "last_heartbeat": "2025-11-14T12:00:05Z",
      "metadata": {
        "edge_id": "us-east-1",
        "geo_location": "US"
      }
    }
  },
  "count": 2
}
```

### Get Services by Type

```http
GET /api/registry/services/storage
GET /api/registry/services/edge
```

Response:
```json
{
  "services": [
    {
      "service_type": "Storage",
      "url": "http://storage-01:8082",
      "hostname": "storage-01",
      "port": 8082,
      "status": "Healthy",
      "last_heartbeat": "2025-11-14T12:00:00Z",
      "metadata": {}
    }
  ],
  "count": 1
}
```

### Get Healthy Services Only

```http
GET /api/registry/services/storage/healthy
GET /api/registry/services/edge/healthy
```

Returns only services with "Healthy" status.

### Get Specific Service

```http
GET /api/registry/service/{service_id}
```

Example:
```http
GET /api/registry/service/storage-01:8082
```

### Deregister a Service

```http
DELETE /api/registry/service/{service_id}
```

## Service Health States

Services can be in one of three states:

- **Healthy**: Last heartbeat received within 30 seconds
- **Degraded**: Last heartbeat between 15-30 seconds ago
- **Unhealthy**: No heartbeat for more than 30 seconds

The health checker runs every 10 seconds and updates service states automatically.

## Using with Frontend

Your frontend can query the service registry to discover available servers:

```javascript
// Get all edge servers
fetch('http://localhost:8080/api/registry/services/edge/healthy')
  .then(res => res.json())
  .then(data => {
    console.log(`Found ${data.count} healthy edge servers`);
    data.services.forEach(edge => {
      console.log(`Edge: ${edge.hostname} at ${edge.url}`);
    });
  });

// Get all storage servers
fetch('http://localhost:8080/api/registry/services/storage/healthy')
  .then(res => res.json())
  .then(data => {
    console.log(`Found ${data.count} healthy storage servers`);
    data.services.forEach(storage => {
      console.log(`Storage: ${storage.hostname} at ${storage.url}`);
    });
  });
```

## Automatic Behavior

### On Server Startup

1. Server reads `REGISTRY_URL` from environment
2. Creates announcement client with server details
3. Attempts to register (up to 5 retries with 5-second delays)
4. Starts heartbeat loop

### During Operation

1. Heartbeat sent every 10 seconds
2. If heartbeat fails, increments failure counter
3. After 6 consecutive failures (1 minute), attempts re-registration
4. Continues indefinitely

### On Server Shutdown

Servers can optionally deregister (currently done on graceful shutdown only).

## Monitoring

Monitor the service registry through logs:

```bash
# Main CDN logs
tail -f logs/cdn.log | grep -i "service"

# Storage server logs
tail -f logs/storage.log | grep -i "heartbeat\|register"

# Edge server logs
tail -f logs/edge.log | grep -i "heartbeat\|register"
```

## Troubleshooting

### Server Not Appearing in Registry

1. Check that `REGISTRY_URL` is set correctly
2. Verify the main CDN server is running
3. Check server logs for registration errors
4. Ensure network connectivity between servers

### Service Shows as Unhealthy

1. Check if the server is running
2. Verify network connectivity
3. Check server logs for heartbeat errors
4. Restart the server to force re-registration

### Frontend Can't Find Servers

1. Verify CORS is configured correctly on main CDN
2. Check that servers are registered: `curl http://localhost:8080/api/registry/services`
3. Ensure you're querying the correct service type
4. Check browser console for network errors

## Example: Complete Setup

### 1. Start Main CDN Server

```bash
cd cdn
cargo run
```

### 2. Start Storage Server

```bash
cd cdn-storage
REGISTRY_URL=http://localhost:8080 cargo run --release
```

### 3. Start Edge Server

```bash
cd cdn-edge
REGISTRY_URL=http://localhost:8080 ORIGIN_URL=http://localhost:8080 cargo run --release
```

### 4. Verify Registration

```bash
curl http://localhost:8080/api/registry/services | jq
```

You should see both servers registered and marked as "Healthy".

## Security Considerations

- The registry API is currently unprotected. In production, add authentication to registry endpoints
- Service announcements don't require authentication. Consider adding HMAC signing for production
- Frontend queries are public. Consider rate limiting in production

## Future Enhancements

- [ ] Add authentication to registry API
- [ ] Implement service groups for load balancing
- [ ] Add service weights/priorities
- [ ] Implement automatic failover
- [ ] Add service capabilities/features discovery
- [ ] Implement service mesh features
