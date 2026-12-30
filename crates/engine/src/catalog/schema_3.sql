-- Schema 3. A new vault has this table from `search.sql`.
CREATE TABLE IF NOT EXISTS listing_media (
  release_id INTEGER NOT NULL REFERENCES listing(release_id) ON DELETE CASCADE,
  kind TEXT NOT NULL,
  size INTEGER NOT NULL,
  PRIMARY KEY (release_id, kind)
) WITHOUT ROWID;
INSERT OR IGNORE INTO listing_media
  SELECT media.release_id, media.kind, files.size
  FROM media JOIN files ON files.id = media.file_id JOIN listing USING (release_id)
  WHERE media.is_main;
