# Distributed Storage Setup Guide

This CDN uses a custom distributed storage system with multiple storage nodes. Files are distributed across nodes and can be retrieved from any node.

## Architecture

```
┌─────────────┐
│   Frontend  │
│  (React UI) │
└──────┬──────┘
       │
       ▼
┌─────────────────┐
│   Edge Server   │  ← Caching Layer (Optional)
│  (cdn-edge)     │
└──────┬──────────┘
       │
       ▼
┌──────────────────┐
│   Origin CDN     │  ← Main API & Database
│    (cdn)         │
└──────┬───────────┘
       │
       ▼
┌──────────────────────────────┐
│    Storage Nodes             │  ← Distributed File Storage
│  ┌─────┐ ┌─────┐ ┌─────┐   │
│  │Node1│ │Node2│ │Node3│   │
│  └─────┘ └─────┘ └─────┘   │
└──────────────────────────────┘
```

## Components

### 1. Origin CDN Server (`cdn`)
- Handles authentication, file metadata, and routing
- Stores file metadata in PostgreSQL
- Tracks which storage nodes have which files
- Distributes uploads across storage nodes using round-robin

### 2. Storage Nodes (`cdn-storage`)
- Simple HTTP servers that store actual file data
- Files are stored by SHA-256 checksum (content-addressed storage)
- Provides PUT/GET/DELETE endpoints for chunks
- No database required - just filesystem storage

### 3. Edge Server (`cdn-edge`) - Optional
- Caching proxy for frequently accessed files
- Reduces load on origin and storage nodes
- LRU cache with configurable size limits

## Quick Start

### Step 1: Start Storage Nodes

You can run multiple storage nodes on different ports or different servers.

**Storage Node 1:**
```bash
cd cdn-storage
cp .env.example .env
# Edit .env:
# STORAGE_DIR=./storage1
# PORT=8082

cargo run --release
```

**Storage Node 2 (Optional):**
```bash
cd cdn-storage
cp .env.example .env.node2
# Edit .env.node2:
# STORAGE_DIR=./storage2
# PORT=8083

PORT=8083 STORAGE_DIR=./storage2 cargo run --release
```

### Step 2: Configure Origin CDN

```bash
cd cdn
cp ../.env.example .env
# Edit .env and add storage nodes:
STORAGE_NODES=http://localhost:8082,http://localhost:8083
```

### Step 3: Start Origin CDN

```bash
cd cdn
cargo run --release
```

### Step 4: Start Edge Server (Optional)

```bash
cd cdn-edge
cp .env.example .env
# Edit .env:
# ORIGIN_URL=http://localhost:8080
# ADMIN_TOKEN=<same as origin>

cargo run --release
```

## How It Works

### File Upload Flow

1. User uploads file via API
2. Origin CDN computes SHA-256 checksum
3. Origin checks if file already exists (deduplication)
4. If new, origin selects a random storage node
5. Origin uploads file to selected storage node
6. Storage node saves file as `/chunks/{checksum}`
7. Origin stores metadata in database:
   - File record (filename, owner, visibility)
   - Location record (which storage node has it)

### File Download Flow

**Direct Download** (`GET /files/{id}`):
1. User requests file by ID
2. Origin checks permissions
3. Origin looks up storage locations
4. Origin returns **HTTP 302 redirect** to storage node
5. Browser/client downloads directly from storage node

**Edge-Cached Download** (via edge server):
1. User requests file via edge server
2. Edge checks local cache
3. If cached: serve immediately
4. If not cached:
   - Edge calls origin's internal API
   - Origin fetches from storage node
   - Origin streams to edge
   - Edge caches and serves to user

## Configuration

### Storage Node Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `STORAGE_DIR` | Directory to store files | `./storage` |
| `PORT` | Port to listen on | `8082` |
| `RUST_LOG` | Logging level | `info` |

### Origin CDN - Storage Settings

| Variable | Description | Example |
|----------|-------------|---------|
| `STORAGE_NODES` | Comma-separated list of storage node URLs | `http://localhost:8082,http://storage1.example.com:8082` |
| `ADMIN_TOKEN` | Token for internal API auth | `your-secret-token` |

### Edge Server Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `ORIGIN_URL` | URL of origin CDN | `http://localhost:8080` |
| `CACHE_DIR` | Local cache directory | `./edge-cache` |
| `ADMIN_TOKEN` | Must match origin's ADMIN_TOKEN | Required |
| `CACHE_MAX_SIZE_MB` | Maximum cache size in MB | `1024` |
| `CACHE_CLEANUP_INTERVAL_S` | Cache cleanup interval in seconds | `60` |

## Production Deployment

### Multiple Storage Nodes Across Servers

**Server 1 - Storage Node:**
```bash
# /etc/systemd/system/cdn-storage.service
[Service]
Environment="STORAGE_DIR=/var/cdn/storage"
Environment="PORT=8082"
ExecStart=/usr/local/bin/cdn-storage
```

**Server 2 - Storage Node:**
```bash
# Same as above but on different server
# Can use same port since it's a different IP
```

**Origin Server:**
```bash
# .env
STORAGE_NODES=http://storage1.example.com:8082,http://storage2.example.com:8082
```

### Scaling Storage

To add more storage capacity:

1. **Start new storage node** on a new server/port
2. **Update origin's STORAGE_NODES** environment variable
3. **Restart origin server** to pick up new configuration
4. New uploads will automatically use all available nodes

### Replication

Currently, each file is stored on **one storage node only**. For redundancy:

**Option 1: Filesystem Replication**
- Use distributed filesystems (GlusterFS, Ceph, etc.)
- Each storage node mounts the replicated filesystem

**Option 2: Application-Level Replication (Future Enhancement)**
- Modify upload logic to store on multiple nodes
- Add replication factor to configuration

## Monitoring

### Check Storage Node Health

```bash
# Check if storage node is running
curl http://localhost:8082/chunks/test

# Should return 404 (node is up but file doesn't exist)
```

### View File Locations

Query the database to see which nodes have which files:

```sql
SELECT f.filename, fl.storage_node_url, f.checksum
FROM files f
JOIN file_locations fl ON f.checksum = fl.file_checksum
WHERE f.id = 123;
```

### Monitor Storage Usage

```bash
# Check storage directory size
du -sh /var/cdn/storage

# Check number of files
find /var/cdn/storage -type f | wc -l
```

## Troubleshooting

### "No storage nodes configured"

**Problem:** Origin returns this error on upload.

**Solution:** Set `STORAGE_NODES` environment variable in origin's `.env` file.

### "File not found on any storage node"

**Problem:** File metadata exists but storage node is unavailable.

**Solutions:**
1. Check storage node is running: `curl http://localhost:8082`
2. Check file exists: `ls storage/{checksum}`
3. Check database has correct location: Query `file_locations` table

### Storage node out of disk space

**Problem:** Storage node can't write new files.

**Solutions:**
1. Add more storage capacity
2. Start additional storage nodes
3. Remove old/unused files

### Performance Issues

**Symptoms:** Slow downloads, high latency.

**Solutions:**
1. Deploy edge servers closer to users
2. Add more storage nodes to distribute load
3. Use CDN/reverse proxy in front of storage nodes
4. Enable HTTP/2 on storage nodes (future enhancement)

## API Reference

### Storage Node API

**Upload Chunk:**
```bash
PUT /chunks/{checksum}
Content-Type: application/octet-stream

[binary data]
```

**Download Chunk:**
```bash
GET /chunks/{checksum}

Response: 200 OK with file data
```

**Delete Chunk:**
```bash
DELETE /chunks/{checksum}

Response: 200 OK
```

### Origin Internal API (for Edge Servers)

**Get File:**
```bash
GET /internal/v1/files/{file_id}
Authorization: Bearer {ADMIN_TOKEN}

Response: 200 OK with file data streamed from storage node
```

## Security Considerations

1. **Storage Nodes Should Not Be Public**
   - Storage nodes should only be accessible by origin/edge servers
   - Use firewall rules to restrict access

2. **Use ADMIN_TOKEN for Internal API**
   - Required for edge server to call origin
   - Keep this token secret

3. **Content-Addressed Storage**
   - Files stored by checksum (SHA-256)
   - Prevents collisions and enables deduplication
   - Checksums are verified on upload

4. **No Direct Storage Access**
   - Users cannot directly access storage nodes
   - All access is controlled by origin CDN
   - Permissions checked at origin level
