CREATE TABLE image_variants (
    id SERIAL PRIMARY KEY,
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    kind VARCHAR NOT NULL,
    label VARCHAR NOT NULL,
    filepath VARCHAR NOT NULL,
    width INTEGER NOT NULL,
    height INTEGER NOT NULL,
    mime VARCHAR NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX image_variants_file_id_idx ON image_variants(file_id);
