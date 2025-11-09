-- Storage nodes for health monitoring and smart selection
CREATE TABLE storage_nodes (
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

CREATE INDEX idx_storage_nodes_healthy ON storage_nodes(is_healthy) WHERE is_healthy = true;

-- File access logs for analytics
CREATE TABLE file_access_logs (
    id BIGSERIAL PRIMARY KEY,
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    access_type TEXT NOT NULL, -- 'download', 'view', 'thumbnail'
    bytes_served BIGINT NOT NULL DEFAULT 0,
    ip_address INET,
    user_agent TEXT,
    referer TEXT,
    accessed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_file_access_logs_file_id ON file_access_logs(file_id);
CREATE INDEX idx_file_access_logs_user_id ON file_access_logs(user_id);
CREATE INDEX idx_file_access_logs_accessed_at ON file_access_logs(accessed_at);

-- User quotas for bandwidth and storage limits
CREATE TABLE user_quotas (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    storage_limit_bytes BIGINT NOT NULL DEFAULT 5368709120, -- 5GB default
    storage_used_bytes BIGINT NOT NULL DEFAULT 0,
    bandwidth_limit_bytes BIGINT NOT NULL DEFAULT 53687091200, -- 50GB/month default
    bandwidth_used_bytes BIGINT NOT NULL DEFAULT 0,
    bandwidth_reset_at TIMESTAMPTZ NOT NULL DEFAULT NOW() + INTERVAL '30 days',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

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

CREATE TRIGGER trigger_reset_bandwidth
    BEFORE UPDATE ON user_quotas
    FOR EACH ROW
    EXECUTE FUNCTION reset_bandwidth_if_needed();

-- Add view count to files table for quick access
ALTER TABLE files ADD COLUMN IF NOT EXISTS view_count BIGINT NOT NULL DEFAULT 0;
ALTER TABLE files ADD COLUMN IF NOT EXISTS download_count BIGINT NOT NULL DEFAULT 0;
ALTER TABLE files ADD COLUMN IF NOT EXISTS total_bytes_served BIGINT NOT NULL DEFAULT 0;
