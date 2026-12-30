-- Schema 2.

-- What an unfinished import has dealt with. Continuing does everything else.
CREATE TABLE finished_steps (
  operation_id INTEGER NOT NULL REFERENCES operations(id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  PRIMARY KEY (operation_id, key)
) WITHOUT ROWID;

-- Finds an archive by a file in it.
CREATE INDEX file_hashes_crc32 ON file_hashes(value, size) WHERE algo = 'crc32';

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
