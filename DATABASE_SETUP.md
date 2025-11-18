# Database Setup Guide

This guide covers setting up the PostgreSQL database for the CDN system.

## Prerequisites

- PostgreSQL 13 or higher
- `psql` command-line tool
- Access to create databases and users

## Option 1: Quick Setup (Fresh Installation)

For a completely fresh installation, use the unified schema script:

```bash
# 1. Create the database and user
sudo -u postgres psql << EOF
CREATE DATABASE cdn_db;
CREATE USER cdn_user WITH ENCRYPTED PASSWORD 'your_secure_password';
GRANT ALL PRIVILEGES ON DATABASE cdn_db TO cdn_user;
\c cdn_db
GRANT ALL ON SCHEMA public TO cdn_user;
ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT ALL ON TABLES TO cdn_user;
ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT ALL ON SEQUENCES TO cdn_user;
EOF

# 2. Apply the unified schema
psql -U cdn_user -d cdn_db -f cdn/migrations/unified_schema.sql

# 3. Update your .env file
echo "DATABASE_URL=postgresql://cdn_user:your_secure_password@localhost/cdn_db" > cdn/.env
```

## Option 2: Using Diesel Migrations

If you're doing development and want to use Diesel's migration system:

```bash
# 1. Install diesel_cli
cargo install diesel_cli --no-default-features --features postgres

# 2. Set your DATABASE_URL
export DATABASE_URL="postgresql://cdn_user:your_secure_password@localhost/cdn_db"

# 3. Run all migrations
cd cdn
diesel migration run

# 4. To rollback the last migration
diesel migration revert

# 5. To redo the last migration
diesel migration redo
```

## Database Schema Overview

### Core Tables

1. **users** - User accounts with email and hashed passwords
2. **files** - Main file metadata (filename, checksum, owner, visibility)
3. **file_locations** - Tracks which storage nodes have which files
4. **storage_nodes** - Health monitoring for distributed storage servers

### Authentication

5. **refresh_tokens** - JWT refresh tokens with expiration
6. **token_blacklist** - Revoked tokens for immediate invalidation

### Features

7. **image_variants** - WebP, AVIF, thumbnails, and optimized versions
8. **short_links** - Shareable short URLs for files
9. **file_access_logs** - Analytics for file downloads and views
10. **user_quotas** - Storage and bandwidth limits per user

## Verification

After setup, verify the schema:

```bash
psql -U cdn_user -d cdn_db -c "\dt"
```

You should see 11 tables:
- `__diesel_schema_migrations` (if using Diesel)
- `file_access_logs`
- `file_locations`
- `files`
- `image_variants`
- `refresh_tokens`
- `short_links`
- `storage_nodes`
- `token_blacklist`
- `user_quotas`
- `users`

## Creating an Admin User

After the database is set up, create an admin user:

```bash
cd cdn
ADMIN_PASSWORD="YourSecurePassword123" ./scripts/create_admin.sh
```

Or manually:

```sql
-- Generate a password hash using argon2 (or use the Rust backend)
INSERT INTO users (email, password_hash, created_at)
VALUES ('admin@example.com', '<argon2_hash>', NOW());
```

## Maintenance

### Cleanup Expired Tokens

The database includes a cleanup function. Run it periodically:

```sql
SELECT cleanup_expired_blacklist_tokens();
```

Or set up a cron job:

```bash
# Add to crontab (runs daily at 2 AM)
0 2 * * * psql -U cdn_user -d cdn_db -c "SELECT cleanup_expired_blacklist_tokens();"
```

### Reset User Bandwidth

Bandwidth quotas reset automatically via trigger when `bandwidth_reset_at` is reached.

### Backup

Regular backups are recommended:

```bash
# Full backup
pg_dump -U cdn_user cdn_db > cdn_backup_$(date +%Y%m%d).sql

# Schema only
pg_dump -U cdn_user cdn_db --schema-only > cdn_schema_backup.sql

# Data only
pg_dump -U cdn_user cdn_db --data-only > cdn_data_backup.sql
```

### Restore

```bash
psql -U cdn_user cdn_db < cdn_backup_20251115.sql
```

## Troubleshooting

### Connection Refused

Check PostgreSQL is running:

```bash
sudo systemctl status postgresql
```

### Permission Denied

Ensure the user has correct privileges:

```sql
GRANT ALL PRIVILEGES ON DATABASE cdn_db TO cdn_user;
\c cdn_db
GRANT ALL ON SCHEMA public TO cdn_user;
```

### Migration Issues

If migrations fail, check the `__diesel_schema_migrations` table:

```sql
SELECT * FROM __diesel_schema_migrations ORDER BY version;
```

To force a migration:

```bash
diesel migration run --migration-dir cdn/migrations
```

## Production Considerations

1. **Use strong passwords** for database users
2. **Enable SSL/TLS** for database connections
3. **Set up connection pooling** (handled by the application)
4. **Configure pg_hba.conf** for network access
5. **Enable query logging** for debugging
6. **Set up automated backups**
7. **Monitor database performance** with pg_stat_statements

### Example production DATABASE_URL:

```bash
DATABASE_URL="postgresql://cdn_user:secure_password@db.example.com:5432/cdn_db?sslmode=require"
```

## Default Quotas

New users get these default quotas:

- **Storage**: 5 GB
- **Bandwidth**: 50 GB/month (auto-resets)

To change defaults, edit the `user_quotas` table definition in `unified_schema.sql`.
