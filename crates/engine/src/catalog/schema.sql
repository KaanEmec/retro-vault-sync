-- Schema 1. Once a version is released, later ones add numbered steps in mod.rs and never edit
-- this file.
-- Paths are relative to the vault, with `/`. Times are UTC text, `2026-12-30T01:02:03Z`.
-- `system` is a vault system id from data/systems.tsv.
-- AUTOINCREMENT where other places keep an id: the id of a removed game is never used again.

CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;

-- A work. Regional editions of one game share it.
CREATE TABLE games (id INTEGER PRIMARY KEY AUTOINCREMENT);

-- The unit of the app: one row in the list, one tick in an export.
CREATE TABLE releases (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  game_id INTEGER NOT NULL REFERENCES games(id),
  system TEXT NOT NULL,
  -- `game`, `pointer`, `shortcut` or `needed` (arcade BIOS and device sets, not listed)
  kind TEXT NOT NULL DEFAULT 'game',
  added_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
CREATE INDEX releases_system ON releases(system);
CREATE INDEX releases_game ON releases(game_id);

-- One row per detail. The shown value is: nothing when cleared, else edited, else imported.
CREATE TABLE release_fields (
  release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
  field TEXT NOT NULL,
  imported TEXT,
  imported_raw TEXT,
  source_id INTEGER REFERENCES sources(id),
  edited TEXT,
  cleared INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (release_id, field)
) WITHOUT ROWID;

-- Every managed file once, however many games use it.
CREATE TABLE files (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  -- NOCASE, so that a vault made on Linux still fits on a Windows drive.
  path TEXT NOT NULL UNIQUE COLLATE NOCASE,
  kind TEXT NOT NULL,               -- rom, media, bios, settings
  size INTEGER NOT NULL,
  mtime INTEGER NOT NULL,           -- seconds since 1970
  sha256 TEXT,
  status TEXT NOT NULL DEFAULT 'unknown', -- unknown, available, missing, changed
  checked_at TEXT
);
CREATE INDEX files_sha256 ON files(sha256);
CREATE INDEX files_status ON files(status) WHERE status IN ('missing', 'changed');

-- Hashes for recognising content. scope: raw, headerless, member:<name>, track:<n>.
CREATE TABLE file_hashes (
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  scope TEXT NOT NULL,
  algo TEXT NOT NULL,
  value TEXT NOT NULL,
  size INTEGER,
  PRIMARY KEY (file_id, scope, algo)
) WITHOUT ROWID;
-- Finds an archive by a file in it.
CREATE INDEX file_hashes_crc32 ON file_hashes(value, size) WHERE algo = 'crc32';

-- The parts of a release in their order. A part without a file was never found, such as
-- a track that a cue sheet names.
CREATE TABLE release_files (
  release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
  -- Path relative to the game's own folder. Exports rebuild the tree from it.
  name TEXT NOT NULL,
  file_id INTEGER REFERENCES files(id),
  -- entry (a single game file), playlist, descriptor, track, disc, member, patch, sidecar, update, addon
  role TEXT NOT NULL,
  is_entry INTEGER NOT NULL DEFAULT 0, -- what is launched
  disc INTEGER,
  position INTEGER NOT NULL,
  PRIMARY KEY (release_id, name)
) WITHOUT ROWID;
CREATE INDEX release_files_file ON release_files(file_id);
CREATE INDEX release_files_missing ON release_files(release_id) WHERE file_id IS NULL;

CREATE TABLE media (
  id INTEGER PRIMARY KEY,
  release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
  file_id INTEGER NOT NULL REFERENCES files(id),
  kind TEXT NOT NULL,               -- MediaType
  is_main INTEGER NOT NULL DEFAULT 0,
  chosen INTEGER NOT NULL DEFAULT 0, -- the person picked this main file
  region TEXT,
  language TEXT,
  disc INTEGER,
  source_id INTEGER REFERENCES sources(id),
  UNIQUE (release_id, file_id, kind)
);
CREATE INDEX media_file ON media(file_id);
CREATE UNIQUE INDEX media_main ON media(release_id, kind) WHERE is_main;

-- BIOS and firmware files. Which game needs which one is worked out from data/bios.tsv.
CREATE TABLE system_files (
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  system TEXT NOT NULL,
  emulator TEXT NOT NULL DEFAULT '',
  grp TEXT NOT NULL,                -- bios, firmware
  name TEXT NOT NULL,               -- the name the emulator wants, may have folders
  PRIMARY KEY (file_id, system, emulator, name)
) WITHOUT ROWID;

CREATE TABLE settings_files (
  file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
  emulator TEXT NOT NULL,
  preset TEXT NOT NULL DEFAULT 'default',
  kind TEXT NOT NULL,               -- settings, core-options, override, remap, shader
  system TEXT,
  release_id INTEGER REFERENCES releases(id) ON DELETE SET NULL,
  PRIMARY KEY (file_id, emulator, preset)
) WITHOUT ROWID;

-- A library that was imported. The same root and product on the same drive is the same source.
-- `volume` and `mount` tell a drive that can be unplugged. They are empty for the computer's own.
CREATE TABLE sources (
  id INTEGER PRIMARY KEY,
  product TEXT NOT NULL,
  version TEXT,
  volume TEXT NOT NULL,
  mount TEXT NOT NULL,
  root TEXT NOT NULL,
  imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  UNIQUE (product, volume, root)
);

-- What the source said about one game, unknown fields included, as JSON of SourceEntry.
CREATE TABLE source_records (
  source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  release_id INTEGER REFERENCES releases(id) ON DELETE SET NULL,
  record TEXT NOT NULL,
  PRIMARY KEY (source_id, key)
) WITHOUT ROWID;
CREATE INDEX source_records_release ON source_records(release_id);

CREATE TABLE source_collections (
  source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  record TEXT NOT NULL,             -- JSON of SourceCollection
  PRIMARY KEY (source_id, name)
) WITHOUT ROWID;

-- Which entry of a game database a file or release matched.
CREATE TABLE matches (
  release_id INTEGER PRIMARY KEY REFERENCES releases(id) ON DELETE CASCADE,
  database TEXT NOT NULL,
  list TEXT NOT NULL,
  version TEXT NOT NULL,
  entry TEXT NOT NULL,
  algo TEXT NOT NULL,               -- sha1, md5, crc32, serial, name
  verified INTEGER NOT NULL
);

-- Games that were looked up in this game database. A game is looked up again when the
-- database, its parts, their hashes or its system change.
CREATE TABLE lookups (
  release_id INTEGER PRIMARY KEY REFERENCES releases(id) ON DELETE CASCADE,
  database TEXT NOT NULL
);
CREATE TRIGGER lookups_new_part AFTER INSERT ON release_files BEGIN
  DELETE FROM lookups WHERE release_id = new.release_id;
END;
CREATE TRIGGER lookups_found_part AFTER UPDATE OF file_id ON release_files BEGIN
  DELETE FROM lookups WHERE release_id = new.release_id;
END;
CREATE TRIGGER lookups_system AFTER UPDATE OF system ON releases BEGIN
  DELETE FROM lookups WHERE release_id = new.id;
END;

CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE);
CREATE TABLE release_tags (
  release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
  tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
  PRIMARY KEY (release_id, tag_id)
) WITHOUT ROWID;
CREATE INDEX release_tags_tag ON release_tags(tag_id);

-- Uncertain things that wait for the person. Rejected ones are kept, so they never return.
CREATE TABLE questions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  grp TEXT NOT NULL,                -- questions with the same group are answered together
  subject TEXT NOT NULL UNIQUE,     -- stable key of the evidence
  release_id INTEGER REFERENCES releases(id) ON DELETE CASCADE,
  proposal TEXT NOT NULL,           -- JSON of Proposal
  state TEXT NOT NULL DEFAULT 'open' -- open, accepted, rejected, ignored
);
CREATE INDEX questions_state ON questions(state, grp);
CREATE INDEX questions_release ON questions(release_id);

-- Problems the person doesn't want to see for now, by `Problem::id`.
CREATE TABLE ignored_problems (id TEXT PRIMARY KEY) WITHOUT ROWID;

-- The person's last change and what it replaced, as JSON, and each picture or value they removed
-- until the app closes.
CREATE TABLE last_change (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  action TEXT NOT NULL,
  before TEXT NOT NULL
);

-- Imports and exports for Activity.
CREATE TABLE operations (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL,               -- import, export
  state TEXT NOT NULL,              -- running, interrupted, partial, done, discarded
  place TEXT NOT NULL,
  product TEXT NOT NULL,
  started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  ended_at TEXT,
  plan TEXT NOT NULL,               -- JSON, enough to continue
  report TEXT                       -- JSON
);

-- What an unfinished import has dealt with. Continuing does everything else.
CREATE TABLE finished_steps (
  operation_id INTEGER NOT NULL REFERENCES operations(id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  PRIMARY KEY (operation_id, key)
) WITHOUT ROWID;
