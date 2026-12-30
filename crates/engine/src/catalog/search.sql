-- Derived from the other tables, so it can be dropped and built again at any time.

-- One row per listed game, so that filtering and sorting touch one small table.
CREATE TABLE listing (
  release_id INTEGER PRIMARY KEY REFERENCES releases(id) ON DELETE CASCADE,
  system TEXT NOT NULL,
  title TEXT NOT NULL,
  sort_key TEXT NOT NULL,           -- without case and accents
  region TEXT NOT NULL,
  genre TEXT NOT NULL,
  favorite INTEGER NOT NULL,
  edited INTEGER NOT NULL,
  size INTEGER NOT NULL,
  status INTEGER NOT NULL,          -- position in Status::ALL
  media INTEGER NOT NULL            -- one bit per position in MediaType::ALL
);

-- Bytes of a listed game's main media. An export adds them up while the person chooses.
CREATE TABLE listing_media (
  release_id INTEGER NOT NULL REFERENCES listing(release_id) ON DELETE CASCADE,
  kind TEXT NOT NULL,               -- MediaType
  size INTEGER NOT NULL,
  PRIMARY KEY (release_id, kind)
) WITHOUT ROWID;

CREATE VIRTUAL TABLE search USING fts5(
  title, other_titles, files, genre, tags, system,
  content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER search_removed AFTER DELETE ON listing BEGIN
  DELETE FROM search WHERE rowid = old.release_id;
END;
