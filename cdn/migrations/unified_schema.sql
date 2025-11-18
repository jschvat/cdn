-- ================================================
-- Unified Database Schema for CDN System
-- ================================================
-- This script creates all tables, indexes, and functions needed
-- for a fresh installation of the CDN system.
--
-- Execute with: psql <connection_string> -f unified_schema.sql
-- ================================================

-- ================================================
-- 1. USERS & AUTHENTICATION
-- ================================================

-- Users table
CREATE TABLE IF NOT EXISTS users (
    id SERIAL PRIMARY KEY,
    email VARCHAR NOT NULL UNIQUE,
    password_hash VARCHAR NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Refresh tokens for JWT authentication
CREATE TABLE IF NOT EXISTS refresh_tokens (
    id SERIAL PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash VARCHAR NOT NULL,
    user_agent VARCHAR,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_refresh_tokens_user_id ON refresh_tokens(user_id);
CREATE INDEX IF NOT EXISTS idx_refresh_tokens_expires_at ON refresh_tokens(expires_at);

-- Token blacklist for immediate revocation
CREATE TABLE IF NOT EXISTS token_blacklist (
    id SERIAL PRIMARY KEY,
    jti VARCHAR(255) NOT NULL UNIQUE,  -- JWT ID (unique identifier for the token)
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_type VARCHAR(20) NOT NULL,   -- 'access' or 'refresh'
    revoked_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL,   -- When the token naturally expires
    reason VARCHAR(255)                -- Optional reason for revocation
);

CREATE INDEX IF NOT EXISTS idx_token_blacklist_jti ON token_blacklist(jti);
CREATE INDEX IF NOT EXISTS idx_token_blacklist_user_id ON token_blacklist(user_id);
CREATE INDEX IF NOT EXISTS idx_token_blacklist_expires_at ON token_blacklist(expires_at);

-- ================================================
-- 2. FILE MANAGEMENT
-- ================================================

-- Main files table
CREATE TABLE IF NOT EXISTS files (
    id SERIAL PRIMARY KEY,
    filename VARCHAR NOT NULL,
    filepath VARCHAR NOT NULL UNIQUE,
    checksum VARCHAR NOT NULL UNIQUE,
    uploaded_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    -- Image processing paths (legacy, now using variants)
    thumbnail_filepath VARCHAR,
    web_optimized_filepath VARCHAR,
    compressed_filepath VARCHAR,

    -- Ownership and visibility
    owner_user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    visibility SMALLINT NOT NULL DEFAULT 2,  -- 0=private, 1=unlisted, 2=public

    -- Analytics counters
    view_count BIGINT NOT NULL DEFAULT 0,
    download_count BIGINT NOT NULL DEFAULT 0,
    total_bytes_served BIGINT NOT NULL DEFAULT 0,

    -- File metadata
    content_type VARCHAR(255),
    file_size BIGINT
);

CREATE INDEX IF NOT EXISTS idx_files_owner_user_id ON files(owner_user_id);
CREATE INDEX IF NOT EXISTS idx_files_visibility ON files(visibility);

-- Image variants (WebP, AVIF, thumbnails, etc.)
CREATE TABLE IF NOT EXISTS image_variants (
    id SERIAL PRIMARY KEY,
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    kind VARCHAR NOT NULL,      -- 'webp', 'avif', 'thumbnail', 'web-optimized'
    label VARCHAR NOT NULL,     -- e.g., '1920x1080', 'thumbnail-200x200'
    filepath VARCHAR NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    mime VARCHAR NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_image_variants_file_id ON image_variants(file_id);

-- ================================================
-- 3. DISTRIBUTED STORAGE
-- ================================================

-- File locations in distributed storage nodes
CREATE TABLE IF NOT EXISTS file_locations (
    id SERIAL PRIMARY KEY,
    file_checksum VARCHAR NOT NULL,
    storage_node_url VARCHAR NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (file_checksum, storage_node_url)
);

CREATE INDEX IF NOT EXISTS idx_file_locations_checksum ON file_locations(file_checksum);

-- Storage nodes for health monitoring and smart selection
CREATE TABLE IF NOT EXISTS storage_nodes (
    id SERIAL PRIMARY KEY,
    url TEXT NOT NULL UNIQUE,
    name TEXT,
    is_healthy BOOLEAN NOT NULL DEFAULT true,
    last_health_check TIMESTAMPTZ,
    disk_total_bytes BIGINT,
    disk_available_bytes BIGINT,
    disk_usage_percent REAL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_storage_nodes_healthy ON storage_nodes(is_healthy) WHERE is_healthy = true;

-- ================================================
-- 4. SHORT LINKS
-- ================================================

-- Short links for easy file/variant sharing
CREATE TABLE IF NOT EXISTS short_links (
    id SERIAL PRIMARY KEY,
    slug VARCHAR NOT NULL UNIQUE,
    file_id INTEGER REFERENCES files(id) ON DELETE CASCADE,
    variant_id INTEGER REFERENCES image_variants(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT short_links_target CHECK (file_id IS NOT NULL OR variant_id IS NOT NULL)
);

CREATE INDEX IF NOT EXISTS idx_short_links_file_id ON short_links(file_id);
CREATE INDEX IF NOT EXISTS idx_short_links_variant_id ON short_links(variant_id);
CREATE INDEX IF NOT EXISTS idx_short_links_expires_at ON short_links(expires_at);

-- ================================================
-- 5. ANALYTICS & QUOTAS
-- ================================================

-- File access logs for analytics
CREATE TABLE IF NOT EXISTS file_access_logs (
    id BIGSERIAL PRIMARY KEY,
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    access_type TEXT NOT NULL,  -- 'download', 'view', 'thumbnail'
    bytes_served BIGINT NOT NULL DEFAULT 0,
    ip_address TEXT,
    user_agent TEXT,
    referer TEXT,
    accessed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_file_access_logs_file_id ON file_access_logs(file_id);
CREATE INDEX IF NOT EXISTS idx_file_access_logs_user_id ON file_access_logs(user_id);
CREATE INDEX IF NOT EXISTS idx_file_access_logs_accessed_at ON file_access_logs(accessed_at);

-- User quotas for bandwidth and storage limits
CREATE TABLE IF NOT EXISTS user_quotas (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    storage_limit_bytes BIGINT NOT NULL DEFAULT 5368709120,      -- 5GB default
    storage_used_bytes BIGINT NOT NULL DEFAULT 0,
    bandwidth_limit_bytes BIGINT NOT NULL DEFAULT 53687091200,   -- 50GB/month default
    bandwidth_used_bytes BIGINT NOT NULL DEFAULT 0,
    bandwidth_reset_at TIMESTAMPTZ NOT NULL DEFAULT NOW() + INTERVAL '30 days',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ================================================
-- 6. FUNCTIONS & TRIGGERS
-- ================================================

-- Function to reset bandwidth usage monthly
CREATE OR REPLACE FUNCTION reset_bandwidth_if_needed()
RETURNS TRIGGER AS $$
BEGIN
    IF NEW.bandwidth_reset_at <= NOW() THEN
        NEW.bandwidth_used_bytes := 0;
        NEW.bandwidth_reset_at := NOW() + INTERVAL '30 days';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trigger_reset_bandwidth ON user_quotas;
CREATE TRIGGER trigger_reset_bandwidth
    BEFORE UPDATE ON user_quotas
    FOR EACH ROW
    EXECUTE FUNCTION reset_bandwidth_if_needed();

-- Cleanup function to remove expired blacklist tokens
CREATE OR REPLACE FUNCTION cleanup_expired_blacklist_tokens()
RETURNS void AS $$
BEGIN
    DELETE FROM token_blacklist WHERE expires_at < NOW();
END;
$$ LANGUAGE plpgsql;

-- ================================================
-- INSTALLATION COMPLETE
-- ================================================
-- All tables, indexes, and functions have been created.
-- You can now run the CDN server.
-- ================================================
