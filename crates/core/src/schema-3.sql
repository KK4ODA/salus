-- Version 3: measurements of wearables beside the records.

-- What a source said, without places and names, to read it again later.
CREATE TABLE record (
  id       INTEGER PRIMARY KEY,
  -- 'export' or 'api'
  source   TEXT NOT NULL CHECK (source IN ('export', 'api')),
  kind     TEXT NOT NULL,
  -- For the export the fingerprint of the file, for the API the first day asked for.
  name     TEXT NOT NULL,
  -- The rules it was read with.
  rules    INTEGER NOT NULL,
  -- When the source said it.
  known_at TEXT NOT NULL,
  -- JSON, compressed.
  content  BLOB NOT NULL,
  UNIQUE (source, kind, name)
) STRICT;

-- One value for a day. A day without one has no row.
CREATE TABLE reading (
  maker     TEXT NOT NULL,
  metric    TEXT NOT NULL,
  day       TEXT NOT NULL,
  value     REAL NOT NULL,
  known_at  TEXT NOT NULL,
  record_id INTEGER NOT NULL REFERENCES record (id),
  PRIMARY KEY (maker, metric, day)
) STRICT, WITHOUT ROWID;
CREATE INDEX reading_by_record ON reading (record_id);

-- Values that the maker has changed since.
CREATE TABLE reading_before (
  id       INTEGER PRIMARY KEY,
  maker    TEXT NOT NULL,
  metric   TEXT NOT NULL,
  day      TEXT NOT NULL,
  value    REAL NOT NULL,
  known_at TEXT NOT NULL
) STRICT;
CREATE INDEX reading_before_by_day ON reading_before (maker, metric, day);

CREATE TABLE session (
  maker     TEXT NOT NULL,
  -- The maker's own number.
  number    INTEGER NOT NULL,
  day       TEXT NOT NULL,
  time      TEXT NOT NULL,
  what      TEXT NOT NULL,
  seconds   REAL,
  metres    REAL,
  heart_avg REAL,
  heart_max REAL,
  known_at  TEXT NOT NULL,
  record_id INTEGER NOT NULL REFERENCES record (id),
  PRIMARY KEY (maker, number)
) STRICT, WITHOUT ROWID;
CREATE INDEX session_by_day ON session (day);
CREATE INDEX session_by_record ON session (record_id);

-- What the API was asked for, to continue where a sync stopped.
CREATE TABLE fetched (
  kind    TEXT NOT NULL,
  day     TEXT NOT NULL,
  at      TEXT NOT NULL,
  -- 1 when the days are so old that Garmin no longer changes them.
  settled INTEGER NOT NULL CHECK (settled IN (0, 1)),
  -- 1 when Garmin does not give this to this account.
  refused INTEGER NOT NULL CHECK (refused IN (0, 1)),
  PRIMARY KEY (kind, day)
) STRICT, WITHOUT ROWID;

-- What the person marks on the time axis.
CREATE TABLE mark (
  id       INTEGER PRIMARY KEY,
  day      TEXT NOT NULL,
  text     TEXT NOT NULL CHECK (text <> ''),
  added_at TEXT NOT NULL
) STRICT;
