-- Version 1. Loaded once by Sqlite.init, inside BEGIN IMMEDIATE.
CREATE TABLE post (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  slug TEXT NOT NULL CHECK(length(slug) BETWEEN 1 AND 120 AND slug NOT LIKE '%..%' AND instr(slug,'/')=0),
  title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 120),
  date TEXT NOT NULL,
  tags TEXT NOT NULL DEFAULT '[]' CHECK(json_type(tags) = 'array'),
  description TEXT NOT NULL DEFAULT '' CHECK(length(description) <= 300),
  cover TEXT NOT NULL DEFAULT '' CHECK(length(cover) <= 300),
  comments INTEGER NOT NULL DEFAULT 1 CHECK(comments IN (0,1)),
  body TEXT NOT NULL DEFAULT '' CHECK(length(body) <= 500000),
  extra TEXT NOT NULL DEFAULT '[]' CHECK(json_type(extra) = 'array'),
  aliases TEXT NOT NULL DEFAULT '[]' CHECK(json_type(aliases) = 'array'),
  words INTEGER NOT NULL DEFAULT 0,
  version INTEGER NOT NULL DEFAULT 1,
  published_revision INTEGER REFERENCES post_revision(id) ON DELETE SET NULL,
  first_published_at INTEGER,
  publish_at INTEGER,
  created_at INTEGER NOT NULL DEFAULT ((CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER))),
  updated_at INTEGER NOT NULL DEFAULT ((CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER))),
  deleted_at INTEGER
) STRICT;
CREATE UNIQUE INDEX post_slug ON post(slug) WHERE deleted_at IS NULL;

CREATE TABLE post_revision (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  post_id INTEGER NOT NULL REFERENCES post(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK(kind IN ('save','publish','import','restore')),
  slug TEXT NOT NULL, title TEXT NOT NULL, date TEXT NOT NULL,
  tags TEXT NOT NULL, description TEXT NOT NULL, cover TEXT NOT NULL,
  comments INTEGER NOT NULL, body TEXT NOT NULL, extra TEXT NOT NULL, words INTEGER NOT NULL,
  saved_at INTEGER NOT NULL DEFAULT ((CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER)))
) STRICT;
CREATE INDEX post_revision_by_post ON post_revision(post_id, id DESC);

CREATE TABLE site_revision (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  data TEXT NOT NULL CHECK(json_type(data) = 'object'),
  saved_at INTEGER NOT NULL DEFAULT ((CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER)))
) STRICT;

CREATE TABLE album (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  slug TEXT NOT NULL UNIQUE CHECK(length(slug) BETWEEN 1 AND 80 AND slug NOT LIKE '%..%' AND instr(slug,'/')=0),
  data TEXT NOT NULL CHECK(json_type(data) = 'object' AND json_type(data,'$.photos') IS 'array'),
  draft INTEGER NOT NULL DEFAULT 1 CHECK(draft IN (0,1)),
  version INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL DEFAULT ((CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER))),
  updated_at INTEGER NOT NULL DEFAULT ((CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER)))
) STRICT;

CREATE TABLE comment (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  post TEXT NOT NULL CHECK(length(post) BETWEEN 1 AND 120),
  parent_id INTEGER REFERENCES comment(id) ON DELETE CASCADE,
  author_name TEXT NOT NULL CHECK(length(author_name) BETWEEN 1 AND 40),
  email TEXT CHECK(length(email) <= 120),
  website TEXT CHECK(length(website) <= 200 AND (website LIKE 'https://%' OR website LIKE 'http://%')),
  content TEXT NOT NULL CHECK(length(content) BETWEEN 1 AND 2000),
  status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','approved')),
  is_owner INTEGER NOT NULL DEFAULT 0 CHECK(is_owner IN (0,1)),
  ip_hash TEXT CHECK(length(ip_hash) <= 64),
  user_agent TEXT CHECK(length(user_agent) <= 300),
  created_at INTEGER NOT NULL DEFAULT ((CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER))),
  approved_at INTEGER
) STRICT;
CREATE INDEX comment_by_post ON comment(post, created_at) WHERE status='approved';
CREATE INDEX comment_pending ON comment(created_at) WHERE status='pending';
CREATE INDEX comment_by_ip ON comment(ip_hash, created_at);
CREATE INDEX comment_parent ON comment(parent_id);

CREATE TABLE trap_hit (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  at INTEGER NOT NULL DEFAULT ((CAST(strftime('%s','now') AS INTEGER)*1000 + CAST(substr(strftime('%f','now'),4,3) AS INTEGER))),
  ip TEXT NOT NULL CHECK(length(ip) <= 45),
  kind TEXT NOT NULL CHECK(kind IN ('visit','login')),
  method TEXT NOT NULL CHECK(length(method) <= 10),
  path TEXT NOT NULL CHECK(length(path) <= 300),
  user_agent TEXT CHECK(length(user_agent) <= 300),
  username TEXT CHECK(length(username) <= 100)
) STRICT;
CREATE INDEX trap_hit_by_time ON trap_hit(at);
