# Frontend Service Discovery Integration

This document explains the frontend integration with the service registry and client location detection features.

## Overview

The frontend now automatically discovers and displays edge and storage servers that announce themselves to the main CDN server. It also includes browser-based geolocation for finding the nearest edge server.

## Features Implemented

### 1. Service Registry API Integration

**File: [`frontend/lib/admin-api.ts`](frontend/lib/admin-api.ts)**

Added new API methods to query the service registry:

```typescript
// Get all registered services
async getAllServices(): Promise<AllServicesResponse>

// Get services by type (storage or edge)
async getServicesByType(serviceType: 'storage' | 'edge'): Promise<ServicesResponse>

// Get only healthy services
async getHealthyServices(serviceType: 'storage' | 'edge'): Promise<ServicesResponse>

// Get specific service info
async getService(serviceId: string): Promise<ServiceInfo>
```

### 2. Edge Servers Page Updates

**File: [`frontend/app/admin/edges/page.tsx`](frontend/app/admin/edges/page.tsx)**

#### Changes:
- **Auto-discovery**: Edge servers are now fetched from the service registry
- **Real-time status**: Shows Healthy, Degraded, or Unhealthy status from heartbeats
- **Browser geolocation**: Added "Detect My Location" button
- **Dynamic updates**: Refreshes every 15 seconds

#### New Features:

**Browser Geolocation Detection:**
```tsx
<Button onClick={handleDetectLocation} disabled={detectingLocation} variant="outline">
  <MapPin className="w-4 h-4 mr-2" />
  {detectingLocation ? "Detecting..." : "Detect My Location"}
</Button>
```

The button uses the browser's `navigator.geolocation` API to automatically detect the user's location and populate the latitude/longitude fields.

**How it works:**
1. User clicks "Detect My Location"
2. Browser requests location permission
3. Once approved, coordinates are automatically filled
4. User can then click "Find Nearest" to find the closest edge server

### 3. Storage Nodes Page Updates

**File: [`frontend/app/admin/storage/page.tsx`](frontend/app/admin/storage/page.tsx)**

#### Changes:
- **Hybrid approach**: Fetches from both database AND service registry
- **Auto-discovered nodes**: Shows storage servers that registered but aren't in the database
- **Real-time health**: Updates health status from heartbeats
- **Visual indicators**: "Auto-discovered" badge for registry-only nodes

#### How it works:
```typescript
// Fetch from both sources
const [dbNodes, servicesResponse] = await Promise.all([
  adminApi.getStorageNodes(), // Database nodes
  adminApi.getServicesByType('storage'), // Service registry
]);

// Combine and merge data
// Shows database nodes WITH registry health info
// PLUS registry-only nodes (auto-discovered)
```

## User Experience

### Edge Servers Page

**Before:**
- Static configuration only
- No auto-discovery
- Manual coordinate entry only

**After:**
- ✅ Automatic edge server discovery
- ✅ Real-time health monitoring
- ✅ Browser location detection
- ✅ One-click "Detect My Location"
- ✅ Shows last heartbeat time
- ✅ Auto-refresh every 15 seconds

### Storage Nodes Page

**Before:**
- Only showed manually configured nodes
- Had to manually add each node

**After:**
- ✅ Shows all registered storage servers
- ✅ Auto-discovered nodes marked with badge
- ✅ Real-time health from heartbeats
- ✅ Combines database + registry data
- ✅ Shows which nodes self-registered

## Client Location Detection

### How It Works

The browser's Geolocation API is used to detect the user's location:

```javascript
navigator.geolocation.getCurrentPosition(
  (position) => {
    const lat = position.coords.latitude;
    const lon = position.coords.longitude;
    // Use coordinates to find nearest edge
  },
  (error) => {
    // Handle errors (permission denied, timeout, etc.)
  }
);
```

### Permission Flow

1. User clicks "Detect My Location"
2. Browser shows permission dialog: "Allow [site] to access your location?"
3. If allowed: Coordinates populate automatically
4. If denied: Error message shown

### Privacy & Security

- **Browser-based**: Location detection happens client-side
- **User control**: Requires explicit permission
- **No storage**: Coordinates are not stored on the server
- **HTTPS**: Geolocation API requires secure context (HTTPS in production)

## GeoDNS Integration

While the frontend detects location, the GeoDNS server uses this information differently:

### Frontend Approach:
- Browser detects location via JavaScript
- Sends coordinates to backend API
- Backend calculates nearest edge server
- Returns edge server URL

### GeoDNS Approach:
- DNS client makes query
- GeoDNS looks up client IP in GeoIP database
- Returns edge server IP based on geographic location
- Works at DNS level (no browser required)

### Why Both?

- **GeoDNS**: Automatic, no user interaction, works for all clients
- **Frontend**: Visual, user-controlled, great for testing and admin tools

## Testing

### Test Edge Server Discovery

1. Start an edge server with service announcement:
   ```bash
   cd cdn-edge
   REGISTRY_URL=http://localhost:8080 \
   ORIGIN_URL=http://localhost:8080 \
   ADMIN_TOKEN=test \
   cargo run --release
   ```

2. Open admin panel: http://localhost:3000/admin/edges
3. You should see the edge server appear within 15 seconds
4. Status should show "Healthy" with green badge

### Test Storage Server Discovery

1. Start a storage server with service announcement:
   ```bash
   cd cdn-storage
   REGISTRY_URL=http://localhost:8080 \
   cargo run --release
   ```

2. Open admin panel: http://localhost:3000/admin/storage
3. Server appears with "Auto-discovered" badge
4. Shows "Healthy" status from heartbeats

### Test Location Detection

1. Open edge servers page
2. Click "Detect My Location" button
3. Allow location permission when prompted
4. Coordinates auto-populate
5. Click "Find Nearest" to test

## API Endpoints Used

### Service Registry
- `GET /api/registry/services` - All services
- `GET /api/registry/services/edge` - All edge servers
- `GET /api/registry/services/storage` - All storage servers
- `GET /api/registry/services/{type}/healthy` - Only healthy services

### Legacy Endpoints (still supported)
- `GET /admin/edge-status` - Old edge endpoint
- `GET /admin/storage-nodes` - Old storage endpoint

## Browser Compatibility

### Geolocation API Support
- ✅ Chrome/Edge: Full support
- ✅ Firefox: Full support
- ✅ Safari: Full support
- ✅ Mobile browsers: Full support

### Requirements
- HTTPS in production (browsers block geolocation on HTTP)
- User permission required
- Works in all modern browsers

## Visual Indicators

### Edge Servers
- 🟢 **Green badge**: "Healthy" - heartbeat within 30 seconds
- 🟠 **Orange badge**: "Degraded" - heartbeat 15-30 seconds ago
- 🔴 **Red badge**: "Offline" - no heartbeat for 30+ seconds

### Storage Nodes
- 🟢 **Green badge**: "Healthy" - active and responding
- 🔴 **Red badge**: "Offline" - not responding
- 🔵 **Blue badge**: "Auto-discovered" - registered via service registry

## Future Enhancements

Potential improvements for the frontend:

- [ ] Real-time updates via WebSocket instead of polling
- [ ] Map view showing edge server locations
- [ ] Distance calculation displayed on UI
- [ ] Performance metrics from edge servers
- [ ] Cache statistics integration
- [ ] Service registry health timeline/graphs
- [ ] Notification when servers go offline
- [ ] Bulk operations on registered servers

## Troubleshooting

### Edge servers not showing
1. Check edge server is running
2. Verify `REGISTRY_URL` environment variable is set
3. Check browser console for API errors
4. Verify main CDN server is accessible

### Storage nodes not showing
1. Check storage server is running
2. Verify service announcement is working
3. Check server logs for registration errors
4. Check CSRF is not blocking requests

### Location detection not working
1. Ensure page is served over HTTPS (in production)
2. Check browser permissions
3. Look for browser console errors
4. Try different browser

### "Auto-discovered" nodes missing data
- This is normal for registry-only nodes
- They don't have database records yet
- Disk space info requires database entry
- Add to database via "Add Storage Node" if needed

## Related Documentation

- [SERVICE_DISCOVERY.md](SERVICE_DISCOVERY.md) - Backend service discovery system
- [.env.example](cdn-edge/.env.example) - Edge server configuration
- [.env.example](cdn-storage/.env.example) - Storage server configuration
