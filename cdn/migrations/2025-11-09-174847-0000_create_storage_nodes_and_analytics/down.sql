-- Remove added columns from files table
ALTER TABLE files DROP COLUMN IF EXISTS view_count;
ALTER TABLE files DROP COLUMN IF EXISTS download_count;
ALTER TABLE files DROP COLUMN IF EXISTS total_bytes_served;

-- Drop user quotas and related triggers
DROP TRIGGER IF EXISTS trigger_reset_bandwidth ON user_quotas;
DROP FUNCTION IF EXISTS reset_bandwidth_if_needed();
DROP TABLE IF EXISTS user_quotas;

-- Drop file access logs
DROP TABLE IF EXISTS file_access_logs;

-- Drop storage nodes
DROP TABLE IF EXISTS storage_nodes;
