CREATE TABLE short_links (
    id SERIAL PRIMARY KEY,
    slug VARCHAR NOT NULL UNIQUE,
    file_id INTEGER REFERENCES files(id) ON DELETE CASCADE,
    variant_id INTEGER REFERENCES image_variants(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT short_links_target CHECK (file_id IS NOT NULL OR variant_id IS NOT NULL)
);

CREATE INDEX short_links_file_id_idx ON short_links(file_id);
CREATE INDEX short_links_variant_id_idx ON short_links(variant_id);
CREATE INDEX short_links_expires_at_idx ON short_links(expires_at);
