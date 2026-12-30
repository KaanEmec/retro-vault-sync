-- The game database. Text only: names and fingerprints of known games.
-- A reader checks user_version before it trusts the tables.
PRAGMA user_version = 1;

CREATE TABLE lists (
  id INTEGER PRIMARY KEY,
  source TEXT NOT NULL,   -- mame, no-intro, redump, retool, or the file that the person added
  name TEXT NOT NULL,
  version TEXT NOT NULL,
  date TEXT NOT NULL,
  notice TEXT NOT NULL,   -- the licence or terms that allow passing it on
  system TEXT             -- vault system id, null for clone lists and support files
);

CREATE TABLE entries (
  id INTEGER PRIMARY KEY,
  list_id INTEGER NOT NULL REFERENCES lists(id),
  name TEXT NOT NULL,     -- as the list writes it
  title TEXT NOT NULL,
  region TEXT,
  revision TEXT,
  serial TEXT,
  parent TEXT NOT NULL,   -- entries of one list with the same value are one game
  name_key TEXT NOT NULL
);
CREATE INDEX entries_name ON entries(name_key);
CREATE INDEX entries_list ON entries(list_id);

CREATE TABLE files (
  entry_id INTEGER NOT NULL REFERENCES entries(id),
  size INTEGER,
  crc32 INTEGER,
  md5 BLOB,
  sha1 BLOB,
  sheet INTEGER NOT NULL, -- a cue or gdi, which differs between copies of one disc
  bad INTEGER NOT NULL
);
CREATE INDEX files_entry ON files(entry_id);
CREATE INDEX files_sha1 ON files(sha1) WHERE sha1 IS NOT NULL;
CREATE INDEX files_md5 ON files(md5) WHERE md5 IS NOT NULL;
CREATE INDEX files_crc ON files(crc32, size) WHERE crc32 IS NOT NULL;

-- One row per serial, upper case letters and digits only.
CREATE TABLE serials (
  serial TEXT NOT NULL,
  entry_id INTEGER NOT NULL REFERENCES entries(id),
  PRIMARY KEY (serial, entry_id)
) WITHOUT ROWID;

