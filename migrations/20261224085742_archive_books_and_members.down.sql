-- Add down migration script here

-- Fails if two members share an exact email (e.g. one archived, one live),
-- or if any email or name is longer than 100 characters.
DROP INDEX members_live_email;

ALTER TABLE members
    ALTER COLUMN email TYPE VARCHAR(100),
    ALTER COLUMN name TYPE VARCHAR(100);

ALTER TABLE members ADD CONSTRAINT members_email_key UNIQUE (email);

ALTER TABLE members DROP COLUMN archived_at;
ALTER TABLE books DROP COLUMN archived_at;
