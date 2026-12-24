-- Add up migration script here

ALTER TABLE books ADD COLUMN archived_at TIMESTAMPTZ;
ALTER TABLE members ADD COLUMN archived_at TIMESTAMPTZ;

ALTER TABLE members DROP CONSTRAINT members_email_key;

ALTER TABLE members
    ALTER COLUMN email TYPE TEXT,
    ALTER COLUMN name TYPE TEXT;

CREATE UNIQUE INDEX members_live_email
    ON members (lower(email)) WHERE archived_at IS NULL;
