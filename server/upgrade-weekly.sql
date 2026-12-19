-- Existing PostgreSQL installations only. Run as an administrator in the blog database.
BEGIN;
SET LOCAL ROLE blog_owner;
CREATE TABLE IF NOT EXISTS blog.weekly_receipt (digest text PRIMARY KEY);
GRANT SELECT, INSERT ON blog.weekly_receipt TO blog_admin;
COMMIT;
