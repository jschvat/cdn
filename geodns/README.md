# GeoDNS - Geographic DNS Routing

A production-ready geographic DNS server that routes users to the nearest edge server based on their location.

## Features

- **Geographic Routing**: Returns different edge server IPs based on client location
- **MaxMind GeoLite2**: Uses MaxMind's GeoLite2-City database for IP geolocation
- **Configurable Regions**: Define custom geographic regions and their edge servers
- **Development Mode**: Disabled by default, easy to enable for production
- **Priority-Based Routing**: Configure priorities when multiple regions match
- **Wildcard Support**: Support for wildcard subdomains (*.cdn.example.com)
- **Logging**: Comprehensive logging with configurable levels
- **Zero Dependencies at Runtime**: Database embedded during build

## Quick Start

### Development (GeoDNS Disabled)

By default, GeoDNS is **disabled** for development:

```bash
cd geodns
cp .env.example .env
cargo run
```

Output:
```
GeoDNS is disabled (GEODNS_ENABLED=false)
This is normal for development environments.
To enable, set GEODNS_ENABLED=true in your .env file
```

This allows development without needing root privileges or complex DNS setup.

### Testing GeoDNS (Development Port)

Enable GeoDNS on a non-privileged port for testing:

```bash
# Edit .env
GEODNS_ENABLED=true
GEODNS_PORT=5354
GEODNS_BIND_ADDRESS=127.0.0.1
GEODNS_DOMAIN=cdn.example.com.
GEODNS_DEFAULT_IP=127.0.0.1
GEODNS_REGIONS=us-east:192.168.1.10:US,CA:20;eu-west:192.168.1.11:GB,FR,DE:10

# Run
cargo run
```

Test with dig:
```bash
# Query from localhost (will use default IP)
dig @127.0.0.1 -p 5354 cdn.example.com

# Response:
# cdn.example.com.  60  IN  A  127.0.0.1
```

### Production Deployment

For production, GeoDNS runs on port 53 (standard DNS port):

```bash
# Configure .env
GEODNS_ENABLED=true
GEODNS_PORT=53
GEODNS_BIND_ADDRESS=0.0.0.0
GEODNS_DOMAIN=cdn.yourcompany.com.
GEODNS_DEFAULT_IP=1.2.3.4
GEODNS_REGIONS=us-east:1.2.3.4:US,CA,MX:30;eu-west:5.6.7.8:GB,FR,DE:25;asia-pacific:9.10.11.12:JP,CN,KR,SG,AU:25

# Build release
cargo build --release

# Run with capabilities (no root needed)
sudo setcap 'cap_net_bind_service=+ep' target/release/geodns
./target/release/geodns

# OR run with systemd (recommended)
sudo systemctl start geodns
```

## Configuration

### Environment Variables

| Variable | Required | Default | Description |
|----------|----------|---------|-------------|
| `GEODNS_ENABLED` | No | `false` | Enable GeoDNS (set to `true` for production) |
| `GEODNS_PORT` | No | `5354` | Port to listen on (53 for production, 5354 for dev) |
| `GEODNS_BIND_ADDRESS` | No | `127.0.0.1` | Bind address (0.0.0.0 for production, 127.0.0.1 for dev) |
| `GEODNS_DOMAIN` | No | `cdn.example.com.` | Domain to serve (must end with `.`) |
| `GEODNS_DEFAULT_IP` | No | `127.0.0.1` | Fallback IP when no region matches |
| `GEODNS_LOG_LEVEL` | No | `info` | Log level (trace, debug, info, warn, error) |
| `GEODNS_REGIONS` | No | `` | Region configuration (see below) |

### Region Configuration Format

The `GEODNS_REGIONS` variable uses this format:

```
name:ip:countries:priority;name:ip:countries:priority;...
```

**Components:**
- **name**: Region identifier (e.g., `us-east`, `eu-west`)
- **ip**: IPv4 address of edge server
- **countries**: Comma-separated ISO 3166-1 alpha-2 codes (e.g., `US,CA,MX`)
- **priority**: Number (higher = preferred when multiple match)

**Examples:**

Single region (US only):
```bash
GEODNS_REGIONS=us-east:1.2.3.4:US:10
```

Two regions (US + Europe):
```bash
GEODNS_REGIONS=us-east:1.2.3.4:US,CA:20;eu-west:5.6.7.8:GB,FR,DE:10
```

Global coverage:
```bash
GEODNS_REGIONS=us-east:1.2.3.4:US,CA,MX:30;us-west:1.2.3.5:US:20;eu-west:5.6.7.8:GB,FR,DE,IT,ES:25;asia-pacific:9.10.11.12:JP,CN,KR,SG,AU:25
```

### Country Codes

Use ISO 3166-1 alpha-2 country codes:

| Code | Country | Code | Country | Code | Country |
|------|---------|------|---------|------|---------|
| US | United States | GB | United Kingdom | JP | Japan |
| CA | Canada | FR | France | CN | China |
| MX | Mexico | DE | Germany | KR | South Korea |
| BR | Brazil | IT | Italy | IN | India |
| AR | Argentina | ES | Spain | AU | Australia |
| CO | Colombia | NL | Netherlands | NZ | New Zealand |
| PE | Peru | BE | Belgium | SG | Singapore |
| CL | Chile | AT | Austria | TH | Thailand |
| | | CH | Switzerland | MY | Malaysia |

Full list: https://en.wikipedia.org/wiki/ISO_3166-1_alpha-2

## How It Works

### 1. Client Queries DNS

```
Client: "What is the IP of cdn.example.com?"
    ↓
GeoDNS Server (port 53)
```

### 2. GeoDNS Looks Up Client Location

```
Client IP: 203.0.113.50
    ↓
MaxMind GeoLite2 Database
    ↓
Location: Tokyo, Japan (Country: JP)
```

### 3. GeoDNS Finds Matching Region

```
Regions configured:
- us-east: US, CA, MX
- eu-west: GB, FR, DE
- asia-pacific: JP, CN, KR, SG, AU  ← MATCH!

Selected: asia-pacific (9.10.11.12)
```

### 4. GeoDNS Returns Edge Server IP

```
Response: cdn.example.com → 9.10.11.12
    ↓
Client connects to nearest edge server
```

## Deployment

### Systemd Service

Create `/etc/systemd/system/geodns.service`:

```ini
[Unit]
Description=GeoDNS Server
After=network.target

[Service]
Type=simple
User=geodns
WorkingDirectory=/opt/geodns
EnvironmentFile=/opt/geodns/.env
ExecStart=/opt/geodns/geodns
Restart=always
RestartSec=10

# Security hardening
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/log/geodns

# Allow binding to port 53
AmbientCapabilities=CAP_NET_BIND_SERVICE

[Install]
WantedBy=multi-user.target
```

Enable and start:
```bash
sudo systemctl enable geodns
sudo systemctl start geodns
sudo systemctl status geodns
```

### Docker Deployment

```dockerfile
FROM rust:1.70 as builder

WORKDIR /build
COPY . .
RUN cargo build --release

FROM debian:bullseye-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*

COPY --from=builder /build/target/release/geodns /usr/local/bin/

# Non-root user
RUN useradd -r -s /bin/false geodns
USER geodns

EXPOSE 53/udp

CMD ["geodns"]
```

docker-compose.yml:
```yaml
version: '3.8'

services:
  geodns:
    build: .
    ports:
      - "53:53/udp"
    environment:
      - GEODNS_ENABLED=true
      - GEODNS_PORT=53
      - GEODNS_BIND_ADDRESS=0.0.0.0
      - GEODNS_DOMAIN=cdn.example.com.
      - GEODNS_DEFAULT_IP=1.2.3.4
      - GEODNS_REGIONS=us-east:1.2.3.4:US,CA:20;eu-west:5.6.7.8:GB,FR:10
    restart: unless-stopped
    cap_add:
      - NET_BIND_SERVICE
```

### Kubernetes Deployment

```yaml
apiVersion: v1
kind: ConfigMap
metadata:
  name: geodns-config
data:
  GEODNS_ENABLED: "true"
  GEODNS_PORT: "53"
  GEODNS_BIND_ADDRESS: "0.0.0.0"
  GEODNS_DOMAIN: "cdn.example.com."
  GEODNS_DEFAULT_IP: "1.2.3.4"
  GEODNS_REGIONS: "us-east:1.2.3.4:US,CA:20;eu-west:5.6.7.8:GB,FR:10"

---
apiVersion: apps/v1
kind: Deployment
metadata:
  name: geodns
spec:
  replicas: 3
  selector:
    matchLabels:
      app: geodns
  template:
    metadata:
      labels:
        app: geodns
    spec:
      containers:
      - name: geodns
        image: your-registry/geodns:latest
        ports:
        - containerPort: 53
          protocol: UDP
        envFrom:
        - configMapRef:
            name: geodns-config
        securityContext:
          capabilities:
            add: ["NET_BIND_SERVICE"]

---
apiVersion: v1
kind: Service
metadata:
  name: geodns
spec:
  type: LoadBalancer
  ports:
  - port: 53
    protocol: UDP
    targetPort: 53
  selector:
    app: geodns
```

## DNS Configuration

### Point Domain to GeoDNS Servers

At your domain registrar, set nameservers for your CDN subdomain:

```
ns1.cdn.example.com  →  203.0.113.10  (GeoDNS server 1)
ns2.cdn.example.com  →  203.0.113.11  (GeoDNS server 2)
```

Then configure delegation:
```
cdn.example.com.  IN  NS  ns1.cdn.example.com.
cdn.example.com.  IN  NS  ns2.cdn.example.com.
```

### Testing

```bash
# Query your GeoDNS server directly
dig @203.0.113.10 cdn.example.com

# Query using system DNS (once delegation is set up)
dig cdn.example.com
```

## Monitoring

### Logs

GeoDNS logs all requests with location information:

```
INFO  GeoDNS Server Starting
INFO    Domain: cdn.example.com.
INFO    Bind: 0.0.0.0:53
INFO    Default IP: 1.2.3.4
INFO    Regions configured: 3
INFO      us-east -> 1.2.3.4 (countries: US, CA, MX, priority: 30)
INFO      eu-west -> 5.6.7.8 (countries: GB, FR, DE, priority: 25)
INFO      asia-pacific -> 9.10.11.12 (countries: JP, CN, KR, SG, AU, priority: 25)
INFO  ✓ GeoDNS server listening on 0.0.0.0:53
INFO  Ready to serve DNS queries for cdn.example.com.
INFO  Client 203.0.113.50 (Tokyo, Japan) -> region 'asia-pacific' (9.10.11.12)
INFO  ✓ Resolved cdn.example.com for 203.0.113.50 -> 9.10.11.12
```

### Prometheus Metrics (Future)

Future versions will expose Prometheus metrics:
- Total queries
- Queries per region
- Cache hit rate
- Response time

## Troubleshooting

### Permission Denied on Port 53

**Error:**
```
Failed to bind to 0.0.0.0:53: Permission denied (os error 13)
Port 53 requires root/admin privileges or CAP_NET_BIND_SERVICE capability
```

**Solutions:**

1. **Use capabilities (recommended):**
   ```bash
   sudo setcap 'cap_net_bind_service=+ep' target/release/geodns
   ./target/release/geodns
   ```

2. **Run as root (not recommended):**
   ```bash
   sudo ./target/release/geodns
   ```

3. **Use development port:**
   ```bash
   GEODNS_PORT=5354 cargo run
   ```

### GeoDNS Not Responding

1. **Check if enabled:**
   ```bash
   grep GEODNS_ENABLED .env
   # Should be: GEODNS_ENABLED=true
   ```

2. **Check logs:**
   ```bash
   GEODNS_LOG_LEVEL=debug cargo run
   ```

3. **Test connectivity:**
   ```bash
   dig @127.0.0.1 -p 5354 cdn.example.com
   ```

### Always Returns Default IP

1. **Check region configuration:**
   ```bash
   grep GEODNS_REGIONS .env
   # Verify format and country codes
   ```

2. **Check GeoIP database:**
   ```bash
   # Should be downloaded during build
   ls -lh target/debug/build/geodns-*/out/GeoLite2-City.mmdb
   ```

3. **Enable debug logging:**
   ```bash
   GEODNS_LOG_LEVEL=debug cargo run
   # Look for "No geo data for X.X.X.X"
   ```

## Security Considerations

1. **Run as non-root user** with capabilities
2. **Bind to 0.0.0.0 only in production** (use 127.0.0.1 in dev)
3. **Rate limiting**: Consider adding rate limiting for production
4. **DDoS protection**: Use DNS firewall or CloudFlare in front
5. **Update GeoIP database**: Keep MaxMind database updated (monthly)
6. **Monitoring**: Monitor query patterns for anomalies
7. **DNSSEC**: Consider adding DNSSEC support for production

## Performance

- **Queries per second**: 10,000+ on modest hardware
- **Latency**: <1ms for local queries
- **Memory usage**: ~50MB (includes embedded GeoIP database)
- **CPU usage**: Minimal (<5% on single core)

## Limitations

- IPv4 only (IPv6/AAAA records not yet supported)
- A records only (no MX, TXT, etc.)
- No recursive resolution (authoritative only)
- Single domain (or wildcard subdomains)

## Future Enhancements

- [ ] IPv6 (AAAA records) support
- [ ] Multiple domain support
- [ ] Prometheus metrics
- [ ] DNS caching/TTL management
- [ ] DNSSEC support
- [ ] Rate limiting per client
- [ ] GeoIP database auto-update
- [ ] Admin API for runtime config updates

## License

Same as parent CDN project

## Support

For issues or questions:
- Check logs with `GEODNS_LOG_LEVEL=debug`
- Review configuration in `.env`
- Test with dig: `dig @127.0.0.1 -p 5354 cdn.example.com`
- Open issue on GitHub
