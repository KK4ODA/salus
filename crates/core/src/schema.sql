-- Version 1. Dates are ISO 8601 text, times are UTC.

CREATE TABLE setting (
  name  TEXT PRIMARY KEY,
  value TEXT
) STRICT;

-- What happened to the archive itself. Never what is in it.
CREATE TABLE event (
  id   INTEGER PRIMARY KEY,
  at   TEXT NOT NULL,
  code TEXT NOT NULL
) STRICT;

CREATE TABLE person (
  id           INTEGER PRIMARY KEY,
  name         TEXT NOT NULL CHECK (name <> ''),
  specialty    TEXT NOT NULL DEFAULT '',
  organization TEXT NOT NULL DEFAULT '',
  address      TEXT NOT NULL DEFAULT '',
  phone        TEXT NOT NULL DEFAULT '',
  fax          TEXT NOT NULL DEFAULT '',
  email        TEXT NOT NULL DEFAULT '',
  website      TEXT NOT NULL DEFAULT '',
  portal       TEXT NOT NULL DEFAULT '',
  note         TEXT NOT NULL DEFAULT '',
  -- 'you' or 'obsidian'
  source       TEXT NOT NULL,
  added_at     TEXT NOT NULL,
  changed_at   TEXT NOT NULL,
  is_pcp       INTEGER NOT NULL DEFAULT 0 CHECK (is_pcp IN (0, 1))
) STRICT;
CREATE UNIQUE INDEX one_pcp ON person (is_pcp) WHERE is_pcp = 1;

CREATE TABLE visit (
  id        INTEGER PRIMARY KEY,
  date      TEXT NOT NULL,
  person_id INTEGER REFERENCES person (id) ON DELETE SET NULL,
  reason    TEXT NOT NULL DEFAULT '',
  note      TEXT NOT NULL DEFAULT '',
  added_at  TEXT NOT NULL
) STRICT;
CREATE INDEX visit_by_date ON visit (date);

-- title to visit_id repeat the latest statement about each field.
CREATE TABLE document (
  id            INTEGER PRIMARY KEY,
  sha256        TEXT NOT NULL UNIQUE,
  original_name TEXT NOT NULL,
  media         TEXT NOT NULL,
  size          INTEGER NOT NULL,
  pages         INTEGER NOT NULL,
  -- 'read', 'no_text', 'not_supported', 'damaged', 'protected' or 'gave_up'
  reading       TEXT NOT NULL,
  -- Fingerprint of the words alone, to notice the same text in another file.
  text_sha256   TEXT,
  same_text_as  INTEGER REFERENCES document (id) ON DELETE SET NULL,
  -- 'picked' or 'folder'
  source        TEXT NOT NULL,
  added_at      TEXT NOT NULL,
  filed_at      TEXT,
  title         TEXT NOT NULL DEFAULT '',
  kind          TEXT NOT NULL DEFAULT '',
  date          TEXT NOT NULL DEFAULT '',
  person_id     INTEGER REFERENCES person (id) ON DELETE SET NULL,
  visit_id      INTEGER REFERENCES visit (id) ON DELETE SET NULL,
  note          TEXT NOT NULL DEFAULT '',
  -- Where the copy in the Cryptomator vault lies.
  vault_name    TEXT
) STRICT;
CREATE INDEX document_by_date ON document (date);
CREATE INDEX document_by_text ON document (text_sha256);

CREATE TABLE original (
  document_id INTEGER PRIMARY KEY REFERENCES document (id) ON DELETE CASCADE,
  content     BLOB NOT NULL
) STRICT;

-- Every value a document's details ever had, and where it came from.
CREATE TABLE statement (
  id          INTEGER PRIMARY KEY,
  document_id INTEGER NOT NULL REFERENCES document (id) ON DELETE CASCADE,
  field       TEXT NOT NULL,
  value       TEXT NOT NULL,
  -- 'read' by a rule from the document, or entered by 'you'
  origin      TEXT NOT NULL,
  -- Counted from 1. Empty when the value came from the file name.
  page        INTEGER,
  quote       TEXT,
  at          TEXT NOT NULL
) STRICT;
CREATE INDEX statement_by_document ON statement (document_id, field);

CREATE VIRTUAL TABLE words USING fts5 (
  text,
  document_id UNINDEXED,
  -- Counted from 1. 0 holds the title, note and file name.
  page UNINDEXED,
  tokenize = "unicode61 remove_diacritics 2",
  prefix = '2 3'
);

-- Files of the import folder that were looked at already.
CREATE TABLE seen (
  name    TEXT NOT NULL,
  size    INTEGER NOT NULL,
  changed INTEGER NOT NULL,
  PRIMARY KEY (name, size, changed)
) STRICT;

-- Vault copies of documents that were removed from Salus since.
CREATE TABLE vault_leftover (
  name TEXT PRIMARY KEY
) STRICT;

CREATE TABLE backup (
  id          INTEGER PRIMARY KEY,
  at          TEXT NOT NULL,
  -- 'backup' or 'drive'
  place       TEXT NOT NULL,
  name        TEXT NOT NULL,
  size        INTEGER NOT NULL,
  documents   INTEGER NOT NULL
) STRICT;
