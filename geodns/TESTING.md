# GeoDNS Testing Guide

## Automated Testing

### Run Full Test Suite

```bash
./test.sh
```

This automated test suite verifies:
- ✅ GeoDNS builds successfully
- ✅ Disabled by default for development
- ✅ Starts correctly when enabled
- ✅ Responds to DNS queries
- ✅ Returns correct A records
- ✅ Handles non-existent domains
- ✅ Logs requests correctly
- ✅ Performance benchmarks

**Expected output:**
```
🎉 All tests passed successfully!

Summary:
  ✓ GeoDNS builds successfully
  ✓ Disabled by default for development
  ✓ Starts correctly when enabled
  ✓ Responds to DNS queries
  ✓ Returns correct A records
  ✓ Handles non-existent domains
  ✓ Logs requests correctly
  ✓ Performance: ~20ms average response time
```

---

## Manual Testing

### Test 1: Verify Disabled by Default

```bash
cargo run
```

**Expected output:**
```
GeoDNS is disabled (GEODNS_ENABLED=false)
This is normal for development environments.
To enable, set GEODNS_ENABLED=true in your .env file
```

✅ **Pass if:** Server doesn't start and shows disabled message

---

### Test 2: Start GeoDNS Server

**Terminal 1: Start server**
```bash
export GEODNS_ENABLED=true
export GEODNS_PORT=5354
export GEODNS_DOMAIN="cdn.example.com."
export GEODNS_REGIONS="us-east:192.168.1.10:US,CA:20;eu-west:192.168.1.20:GB,FR:10"
cargo run
```

**Expected output:**
```
INFO  GeoDNS Server Starting
INFO    Domain: cdn.example.com.
INFO    Bind: 127.0.0.1:5354
INFO    Default IP: 127.0.0.1
INFO    Regions configured: 2
INFO      us-east -> 192.168.1.10 (countries: US, CA, priority: 20)
INFO      eu-west -> 192.168.1.20 (countries: GB, FR, priority: 10)
INFO  ✓ GeoDNS server listening on 127.0.0.1:5354
INFO  Ready to serve DNS queries for cdn.example.com.
```

✅ **Pass if:** Server starts and displays configuration

---

### Test 3: Query with dig (Terminal 2)

**Basic query:**
```bash
dig @127.0.0.1 -p 5354 cdn.example.com
```

**Expected output:**
```
;; ANSWER SECTION:
cdn.example.com.        60      IN      A       127.0.0.1
```

✅ **Pass if:** Returns an IP address (default 127.0.0.1 for localhost)

---

### Test 4: Short Format Query

```bash
dig @127.0.0.1 -p 5354 cdn.example.com +short
```

**Expected output:**
```
127.0.0.1
```

✅ **Pass if:** Returns just the IP address

---

### Test 5: Query Non-Existent Domain

```bash
dig @127.0.0.1 -p 5354 notourcdomain.com
```

**Expected output:**
```
;; ->>HEADER<<- opcode: QUERY, status: NXDOMAIN
```

✅ **Pass if:** Returns NXDOMAIN status (no answer section)

---

### Test 6: Multiple Queries

```bash
for i in {1..10}; do
  dig @127.0.0.1 -p 5354 cdn.example.com +short
done
```

**Expected output:**
```
127.0.0.1
127.0.0.1
127.0.0.1
... (10 times)
```

✅ **Pass if:** All queries return consistent results

---

### Test 7: Check Server Logs

Watch Terminal 1 (server) for logs:

**Expected log entries:**
```
INFO  Client 127.0.0.1 (Unknown, Unknown) -> region 'default' (127.0.0.1)
INFO  ✓ Resolved cdn.example.com for 127.0.0.1 -> 127.0.0.1
```

✅ **Pass if:** Each query is logged with client IP and response

---

### Test 8: Performance Test

```bash
# Install Apache Bench if needed: sudo apt-get install apache2-utils

# 1000 queries as fast as possible
time for i in {1..1000}; do
  dig @127.0.0.1 -p 5354 cdn.example.com +short > /dev/null 2>&1
done
```

**Expected:**
- Should complete in 20-30 seconds
- Average ~20-30ms per query

✅ **Pass if:** Completes without errors

---

### Test 9: Different DNS Query Tools

**Using nslookup:**
```bash
nslookup -port=5354 cdn.example.com 127.0.0.1
```

**Using host:**
```bash
host -p 5354 cdn.example.com 127.0.0.1
```

✅ **Pass if:** All tools return the same IP

---

### Test 10: Configuration Validation

**Missing required config:**
```bash
GEODNS_ENABLED=true \
GEODNS_PORT=5354 \
GEODNS_DOMAIN="invalid-domain-no-dot" \
cargo run
```

**Expected output:**
```
ERROR Configuration validation failed: Domain must end with '.': invalid-domain-no-dot
```

✅ **Pass if:** Validation error is shown

---

### Test 11: Invalid Region Configuration

```bash
GEODNS_ENABLED=true \
GEODNS_PORT=5354 \
GEODNS_DOMAIN="cdn.example.com." \
GEODNS_REGIONS="bad:format:here" \
cargo run
```

**Expected output:**
```
ERROR Configuration validation failed: Invalid region definition: bad:format:here
```

✅ **Pass if:** Configuration error is shown

---

## Production-Like Testing

### Test with Real Edge Server IPs

```bash
# Terminal 1: Start GeoDNS with production-like config
GEODNS_ENABLED=true \
GEODNS_PORT=5354 \
GEODNS_DOMAIN="cdn.example.com." \
GEODNS_DEFAULT_IP="1.2.3.4" \
GEODNS_REGIONS="us-east:1.2.3.4:US,CA:30;eu-west:5.6.7.8:GB,FR,DE:20" \
GEODNS_LOG_LEVEL=debug \
cargo run

# Terminal 2: Query
dig @127.0.0.1 -p 5354 cdn.example.com +short
```

**Expected:** Returns one of the configured IPs (1.2.3.4 or 5.6.7.8 based on client location)

---

### Test Wildcard Domain

```bash
# Configure wildcard
GEODNS_ENABLED=true \
GEODNS_PORT=5354 \
GEODNS_DOMAIN="*.cdn.example.com." \
cargo run

# Test subdomains
dig @127.0.0.1 -p 5354 media.cdn.example.com +short
dig @127.0.0.1 -p 5354 static.cdn.example.com +short
dig @127.0.0.1 -p 5354 images.cdn.example.com +short
```

**Expected:** All subdomains return the same IP

✅ **Pass if:** All subdomains resolve correctly

---

### Test Priority-Based Selection

```bash
# Multiple regions with same country but different priorities
GEODNS_ENABLED=true \
GEODNS_PORT=5354 \
GEODNS_REGIONS="us-east-1:1.2.3.4:US:30;us-east-2:1.2.3.5:US:20;us-west:1.2.3.6:US:10" \
cargo run

# Query from US
dig @127.0.0.1 -p 5354 cdn.example.com +short
```

**Expected:** Should return 1.2.3.4 (highest priority: 30)

---

## Troubleshooting Tests

### Test Port 53 (Requires Capabilities)

```bash
# Build release
cargo build --release

# Grant capability
sudo setcap 'cap_net_bind_service=+ep' target/release/geodns

# Test on port 53
GEODNS_ENABLED=true \
GEODNS_PORT=53 \
GEODNS_DOMAIN="cdn.example.com." \
./target/release/geodns

# Query (no port needed)
dig @127.0.0.1 cdn.example.com
```

✅ **Pass if:** Works on standard DNS port 53

---

### Test Bind to All Interfaces

```bash
# Start on all interfaces
GEODNS_ENABLED=true \
GEODNS_PORT=5354 \
GEODNS_BIND_ADDRESS="0.0.0.0" \
GEODNS_DOMAIN="cdn.example.com." \
cargo run

# Query from another machine on your network
dig @YOUR_SERVER_IP -p 5354 cdn.example.com
```

✅ **Pass if:** Accessible from other machines on network

---

## Integration Testing

### Test with Real GeoIP Detection

From a server with a real public IP (not localhost):

```bash
# Query GeoDNS from different locations
# US server should get US-east IP
# EU server should get EU-west IP
# Asia server should get default IP (if no Asia region)

# From US:
dig @geodns-server -p 5354 cdn.example.com +short
# Should return: 1.2.3.4 (US-east IP)

# From EU:
dig @geodns-server -p 5354 cdn.example.com +short
# Should return: 5.6.7.8 (EU-west IP)
```

---

## Performance Benchmarks

### Queries Per Second Test

```bash
# Using dnsperf (install: sudo apt-get install dnsperf)

# Create query file
echo "cdn.example.com A" > queries.txt

# Run benchmark
dnsperf -s 127.0.0.1 -p 5354 -d queries.txt -l 10

# Expected: 5,000+ queries/second
```

---

## Test Checklist

- [ ] ✅ Test 1: Disabled by default
- [ ] ✅ Test 2: Server starts when enabled
- [ ] ✅ Test 3: Basic dig query works
- [ ] ✅ Test 4: Short format query works
- [ ] ✅ Test 5: NXDOMAIN for non-existent domains
- [ ] ✅ Test 6: Multiple queries consistent
- [ ] ✅ Test 7: Logs show requests
- [ ] ✅ Test 8: Performance acceptable
- [ ] ✅ Test 9: Works with different DNS tools
- [ ] ✅ Test 10: Configuration validation works
- [ ] ✅ Test 11: Invalid config rejected
- [ ] ⏭️ Test with real edge IPs (optional)
- [ ] ⏭️ Test wildcard domains (optional)
- [ ] ⏭️ Test priority selection (optional)
- [ ] ⏭️ Test port 53 (optional)
- [ ] ⏭️ Test on all interfaces (optional)
- [ ] ⏭️ Integration test from real locations (production)

---

## Common Issues & Solutions

### Issue: "dig: command not found"

**Solution:**
```bash
sudo apt-get install dnsutils
```

### Issue: "Permission denied" on port 53

**Solution:**
```bash
# Use non-privileged port for testing
GEODNS_PORT=5354

# Or grant capability for production
sudo setcap 'cap_net_bind_service=+ep' target/release/geodns
```

### Issue: No response from server

**Check:**
1. Server is running: `ps aux | grep geodns`
2. Correct port: `netstat -tulpn | grep 5354`
3. Firewall allows UDP: `sudo ufw allow 5354/udp`

### Issue: Always returns default IP

**Check:**
1. Region configuration: `echo $GEODNS_REGIONS`
2. Localhost has no geo data (expected)
3. Test from real public IP for accurate results

---

## Next Steps After Testing

1. ✅ All basic tests pass → Ready for staging
2. ⏭️ Test in staging environment
3. ⏭️ Monitor performance metrics
4. ⏭️ Test from multiple geographic locations
5. ⏭️ Configure production regions
6. ⏭️ Deploy to production

---

**Last Updated:** 2025-11-13
**Test Script:** `./test.sh` (automated)
**Manual Tests:** Follow this guide
