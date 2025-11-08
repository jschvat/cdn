CREATE TABLE file_locations (
    id SERIAL PRIMARY KEY,
    file_checksum VARCHAR NOT NULL,
    storage_node_url VARCHAR NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (file_checksum, storage_node_url)
);