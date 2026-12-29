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

CREATE VIRTUAL TABLE search USING fts5(
  title, other_titles, files, genre, tags, system,
  content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER search_removed AFTER DELETE ON listing BEGIN
  DELETE FROM search WHERE rowid = old.release_id;
END;
