DO $$ BEGIN
  CREATE UNIQUE INDEX unique_short_links_slug ON short_links(slug);
EXCEPTION
  WHEN duplicate_table THEN NULL;
END $$;

