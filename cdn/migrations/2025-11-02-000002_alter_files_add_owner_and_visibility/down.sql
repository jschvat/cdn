ALTER TABLE files
  DROP COLUMN IF EXISTS owner_user_id,
  DROP COLUMN IF EXISTS visibility;

