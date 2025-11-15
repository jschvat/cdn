# Quick Start Guide

Easy-to-use scripts for running your CDN service.

## Scripts

### Development Mode (Both Frontend & Backend)
```bash
./start-dev.sh
```

**What it does:**
- ✅ Starts Rust backend on http://127.0.0.1:8080
- ✅ Starts React frontend on http://localhost:5173
- ✅ Shows colored output from both servers
- ✅ Graceful shutdown with Ctrl+C
- ✅ Auto-cleanup on exit

**Output:**
- 🔵 Blue: Backend messages
- 🟢 Green: Frontend messages

### Production Mode (Backend Only)
```bash
./start-prod.sh
```

**What it does:**
- ✅ Builds optimized release binary
- ✅ Starts production server
- ✅ Validates environment configuration
- ✅ Graceful shutdown with Ctrl+C

## First-Time Setup

### 1. Configure Backend
```bash
cd cdn
cp ../.env.example .env
nano .env  # Edit configuration
```

**Required settings:**
```bash
# Generate secure JWT secrets
JWT_ACCESS_SECRET=$(openssl rand -base64 32)
JWT_REFRESH_SECRET=$(openssl rand -base64 32)

# Set database URL
DATABASE_URL=postgres://user:password@localhost/cdn_db
```

### 2. Setup Database
```bash
cd cdn

# Create database
createdb cdn_db

# Run migrations
diesel migration run
```

### 3. Create Admin User
```bash
cd scripts
ADMIN_PASSWORD="YourSecurePassword123" ./create_admin.sh
```

Default credentials:
- Email: `admin@example.com`
- Password: `Admin12345` (or your custom password)

### 4. Install Frontend Dependencies
```bash
cd frontend
npm install
```

## Quick Commands

### Start Everything (Development)
```bash
./start-dev.sh
```

### Stop Servers
Press `Ctrl+C` in the terminal running the script.

### View Logs
Output is shown directly in the terminal with colored prefixes:
- 🔵 `[Backend]` - Backend server logs
- 🟢 `[Frontend]` - Frontend dev server logs

### Check Server Status
```bash
# Backend health
curl http://127.0.0.1:8080/metrics

# Cache statistics
curl http://127.0.0.1:8080/admin/cache-stats

# User stats (requires auth)
curl -H "Authorization: Bearer YOUR_TOKEN" http://127.0.0.1:8080/stats
```

## URLs

### Development
| Service | URL |
|---------|-----|
| Frontend | http://localhost:5173 |
| Backend API | http://127.0.0.1:8080 |
| Prometheus Metrics | http://127.0.0.1:8080/metrics |
| Cache Stats | http://127.0.0.1:8080/admin/cache-stats |

### Production
| Service | URL |
|---------|-----|
| Backend API | http://127.0.0.1:8080 |
| Prometheus Metrics | http://127.0.0.1:8080/metrics |
| Cache Stats | http://127.0.0.1:8080/admin/cache-stats |

*For production, serve the frontend as static files via Nginx or a CDN.*

## Troubleshooting

### Port Already in Use
```bash
# Find process using port 8080
lsof -i :8080

# Kill it
kill -9 <PID>
```

### Database Connection Error
```bash
# Check PostgreSQL is running
systemctl status postgresql

# Test connection
psql $DATABASE_URL -c "SELECT 1"
```

### JWT Secrets Missing
```bash
# Generate new secrets
openssl rand -base64 32  # JWT_ACCESS_SECRET
openssl rand -base64 32  # JWT_REFRESH_SECRET

# Add to cdn/.env
echo "JWT_ACCESS_SECRET=<your-secret-here>" >> cdn/.env
echo "JWT_REFRESH_SECRET=<your-secret-here>" >> cdn/.env
```

### Frontend Won't Start
```bash
# Reinstall dependencies
cd frontend
rm -rf node_modules package-lock.json
npm install
```

### Backend Won't Compile
```bash
# Clean and rebuild
cd cdn
cargo clean
cargo build --release
```

## Manual Start (Alternative)

If you prefer to start servers manually:

### Backend
```bash
cd cdn
cargo run --release
```

### Frontend
```bash
cd frontend
npm run dev
```

## Environment Variables

### Backend (.env in cdn/)
```bash
# Required
DATABASE_URL=postgres://user:password@localhost/cdn_db
JWT_ACCESS_SECRET=your-secret-here
JWT_REFRESH_SECRET=your-secret-here

# Optional (with defaults)
ACCESS_TOKEN_TTL_MIN=15
REFRESH_TOKEN_TTL_DAYS=30
MAX_UPLOAD_BYTES=52428800  # 50MB
RATE_LIMIT_PER_SECOND=20
CORS_ALLOW_ORIGIN=http://localhost:5173
ENABLE_WEBP_LOSSY=true
ENABLE_AVIF=true
```

### Frontend (.env in frontend/)
```bash
# Optional (defaults to http://127.0.0.1:8080)
VITE_API_BASE_URL=http://127.0.0.1:8080
```

## Performance Monitoring

### Cache Statistics
```bash
curl http://127.0.0.1:8080/admin/cache-stats
```

**Output:**
```json
{
  "file_metadata_cached": 1234,
  "checksum_cache_size": 2468,
  "slug_cache_size": 567,
  "status": "healthy"
}
```

### Prometheus Metrics
```bash
curl http://127.0.0.1:8080/metrics
```

## Production Deployment

For production deployment, see:
- [README.md](README.md) - Full deployment guide
- [PERFORMANCE.md](PERFORMANCE.md) - Performance optimizations

### Quick Production Checklist
- [ ] Set strong JWT secrets
- [ ] Configure HTTPS reverse proxy (Nginx/Caddy)
- [ ] Set `CORS_ALLOW_ORIGIN` to your domain
- [ ] Build frontend: `cd frontend && npm run build`
- [ ] Serve frontend static files via Nginx
- [ ] Configure database backups
- [ ] Set up monitoring (Grafana + Prometheus)
- [ ] Configure firewall rules
- [ ] Enable rate limiting
- [ ] Set up log rotation

## Support

For issues and questions:
- Check [README.md](README.md) for detailed documentation
- Check [PERFORMANCE.md](PERFORMANCE.md) for optimization details
- Open an issue on GitHub

---

**Happy coding! 🚀**
