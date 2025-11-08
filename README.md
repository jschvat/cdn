# CDN Service - Media Upload & Management

A modern, secure CDN service built with Rust (Actix-web) and React with TypeScript. Features file upload, image processing, user authentication, short link generation, and **distributed storage** across multiple nodes.

## Features

### Backend (Rust/Actix-web)
- **Secure Authentication**: JWT-based auth with access & refresh tokens
- **User Management**: Registration, login, token refresh, logout
- **File Upload**: Multi-file upload with deduplication by SHA-256 checksum
- **Image Processing**: Automatic thumbnail, web-optimized, WebP, and AVIF variants
- **Video & Audio Processing**: Configurable transcoding presets
- **Short Links**: Generate shareable short links for files and variants
- **File Management**: Rename, delete, visibility control (private/unlisted/public)
- **Rate Limiting**: Protects upload and auth endpoints from abuse
- **Compression**: Automatic gzip/brotli compression
- **Metrics**: Prometheus metrics endpoint
- **Security**: Argon2 password hashing, user agent tracking, input validation
- **Distributed Storage**: Custom storage nodes for horizontal scaling without cloud dependencies

### Frontend (React/TypeScript)
- **Modern UI**: Beautiful gradient design with tab-based navigation
- **File Upload**: Drag-and-drop interface with progress indicators
- **File Management**: Grid view of uploaded files with inline editing
- **Authentication**: Login/register with form validation
- **Short Links**: Create and manage shareable links
- **Responsive**: Mobile-friendly design
- **Real-time Updates**: Automatic token refresh and error handling

## Security Improvements

This version includes the following security enhancements:

1. **No Default Secrets**: JWT secrets are required via environment variables
2. **Secure Authorization**: Unknown visibility values default to private (secure by default)
3. **Input Validation**: Email format and strong password complexity validation
4. **Rate Limiting**: Auth endpoints limited to 2 req/sec to prevent brute force
5. **User Agent Tracking**: Refresh tokens track user agents for security auditing
6. **Strong Password Requirements**: Minimum 12 characters with uppercase, lowercase, numbers, and special characters
7. **Proper Error Handling**: No server panics from authentication errors
8. **File Size Validation**: Per-chunk size limits prevent memory exhaustion attacks
9. **Anonymous Upload Support**: Anonymous users can upload with private visibility by default

## Getting Started

> **📦 Distributed Storage**: This CDN uses custom storage nodes instead of S3/cloud storage. See [DISTRIBUTED_STORAGE.md](DISTRIBUTED_STORAGE.md) for architecture and setup details.

### Prerequisites
- Rust 1.70+ and Cargo
- Node.js 18+ and npm
- PostgreSQL 14+
- FFmpeg (for video/audio processing - optional)

### Backend Setup

1. **Start Storage Nodes** (at least one required):
   ```bash
   cd cdn-storage
   cp .env.example .env
   # Edit .env to set STORAGE_DIR and PORT
   cargo run --release
   ```

   **For multiple storage nodes**, run on different ports:
   ```bash
   PORT=8083 STORAGE_DIR=./storage2 cargo run --release
   ```

2. **Setup Database**:
   ```bash
   # Create PostgreSQL database
   createdb cdn_db

   # Run Diesel migrations
   diesel migration run
   ```

3. **Build CDN Server**:
   ```bash
   cd cdn
   cargo build --release
   ```

4. **Configure Environment**:
   ```bash
   cp ../.env.example .env
   # Edit .env and set:
   # - JWT secrets (required)
   # - Database URL (required)
   # - Storage nodes (required)

   # Generate secure secrets:
   openssl rand -base64 32  # for JWT_ACCESS_SECRET
   openssl rand -base64 32  # for JWT_REFRESH_SECRET

   # Example .env:
   # STORAGE_NODES=http://localhost:8082,http://localhost:8083
   ```

5. **Run Backend**:
   ```bash
   cargo run --release
   ```

   Server runs on `http://127.0.0.1:8080`

6. **Create Admin Account**:
   ```bash
   # In a new terminal, run the admin creation script
   cd ../scripts
   ./create_admin.sh
   ```

   This creates a default admin account:
   - Email: `admin@example.com`
   - Password: `Admin12345!@` (meets security requirements)

   See [scripts/README.md](scripts/README.md) for more options.

### Frontend Setup

1. **Install dependencies**:
   ```bash
   cd frontend
   npm install
   ```

2. **Configure API endpoint** (optional):
   ```bash
   # Create .env file if you need to change the backend URL
   echo "VITE_API_BASE_URL=http://127.0.0.1:8080" > .env
   ```

3. **Run Development Server**:
   ```bash
   npm run dev
   ```

   Frontend runs on `http://localhost:5173`

4. **Build for Production**:
   ```bash
   npm run build
   ```

## API Endpoints

### Authentication
- `POST /auth/register` - Register new user
- `POST /auth/login` - Login with email/password
- `POST /auth/refresh` - Refresh access token
- `POST /auth/logout` - Revoke refresh token
- `GET /auth/me` - Get current user info

### File Management
- `POST /upload` - Upload files (authenticated or anonymous)
- `GET /files` - List user's files (authenticated)
- `GET /files/{id}` - Download file
- `GET /files/{id}/variants` - Get best variant for Accept header
- `PATCH /files/{id}` - Update file (rename, visibility)
- `DELETE /files/{id}` - Delete file

### Short Links
- `POST /files/{id}/short-links` - Create short link
- `GET /files/{id}/short-links` - List file's short links
- `GET /s/{slug}` - Resolve short link (redirect)

### Media Serving
- `GET /media/*` - Serve static uploaded files

### Admin
- `POST /admin/cleanup` - Cleanup orphaned files (requires ADMIN_TOKEN)

### Monitoring
- `GET /metrics` - Prometheus metrics

## File Visibility

- **0 (Private)**: Only the owner can access
- **1 (Unlisted)**: Anyone with the link can access
- **2 (Public)**: Listed and accessible to everyone

## Environment Variables

See `.env.example` for all available configuration options.

### Required
- `DATABASE_URL` - PostgreSQL connection string
- `JWT_ACCESS_SECRET` - Secret for access tokens
- `JWT_REFRESH_SECRET` - Secret for refresh tokens

### Optional
- `ARGON2_PEPPER` - Additional password security
- `ACCESS_TOKEN_TTL_MIN` - Access token lifetime (default: 15)
- `REFRESH_TOKEN_TTL_DAYS` - Refresh token lifetime (default: 30)
- `MAX_UPLOAD_BYTES` - Max file size (default: 50MB)
- `RATE_LIMIT_PER_SECOND` - Upload rate limit (default: 20)
- `CORS_ALLOW_ORIGIN` - CORS origin (default: http://localhost:5173)
- `ENABLE_WEBP_LOSSY` - Enable WebP conversion (default: true)
- `ENABLE_AVIF` - Enable AVIF conversion (default: true)

## Architecture

```
cdn/
├── src/
│   ├── main.rs          # Server setup, routes
│   ├── auth.rs          # Authentication & JWT
│   ├── handlers.rs      # Request handlers
│   ├── models.rs        # Database models
│   ├── schema.rs        # Database schema (Diesel)
│   └── db.rs            # Database connection
├── migrations/          # SQL migrations
└── Cargo.toml          # Dependencies

frontend/
├── src/
│   ├── App.tsx          # Main React component
│   ├── App.css          # Styles
│   ├── main.tsx         # Entry point
│   └── index.css        # Global styles
└── package.json         # Dependencies
```

## Image Processing

Images automatically generate:
- **Thumbnails**: 128x128 JPEG
- **Web Variants**: Multiple sizes (1920, 1280, 800px wide)
- **WebP**: Lossy compression at 80% quality
- **AVIF**: Modern format at 50% quality

Best variant is served based on `Accept` header and `size` query param.

## Development

### Running Tests
```bash
cd cdn
cargo test
```

### Linting
```bash
# Rust
cargo clippy

# Frontend
cd frontend
npm run lint
```

### Database Migrations
```bash
# Create new migration
diesel migration generate <name>

# Run migrations
diesel migration run

# Revert migration
diesel migration revert
```

## Production Deployment

1. **Use HTTPS**: Deploy behind a reverse proxy (Nginx, Caddy, Traefik)
2. **Set Secure Secrets**: Generate strong random JWT secrets
3. **Configure CORS**: Set `CORS_ALLOW_ORIGIN` to your frontend domain
4. **Enable Object Storage**: Configure S3-compatible storage for uploads
5. **Setup Monitoring**: Use Prometheus to scrape `/metrics` endpoint
6. **Backup Database**: Regular PostgreSQL backups
7. **Log Aggregation**: Capture structured logs with tracing subscriber
8. **Rate Limiting**: Adjust rate limits based on your traffic
9. **Resource Limits**: Configure `max_connections`, `workers`, etc.

## License

MIT License - See LICENSE file for details

## Contributing

1. Fork the repository
2. Create a feature branch
3. Make your changes
4. Add tests if applicable
5. Submit a pull request

## Troubleshooting

### "JWT secrets must be set" error
Make sure `JWT_ACCESS_SECRET` and `JWT_REFRESH_SECRET` are set in your `.env` file.

### Database connection errors
Verify `DATABASE_URL` is correct and PostgreSQL is running:
```bash
psql $DATABASE_URL -c "SELECT 1"
```

### CORS errors in browser
Set `CORS_ALLOW_ORIGIN` to match your frontend URL (e.g., `http://localhost:5173`)

### File upload fails
Check:
- `MAX_UPLOAD_BYTES` is large enough
- Upload directories exist and are writable
- Disk space is available

### Rate limiting too aggressive
Adjust `RATE_LIMIT_PER_SECOND` and `RATE_LIMIT_BURST` in `.env`

## Support

For issues and questions, please open an issue on GitHub.
