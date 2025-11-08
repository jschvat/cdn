ALTER TABLE files
ADD COLUMN thumbnail_filepath VARCHAR,
ADD COLUMN web_optimized_filepath VARCHAR,
ADD COLUMN compressed_filepath VARCHAR;