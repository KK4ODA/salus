-- Version 2: telling the primary care physician about specialist visits.

-- 1 when visits to this person need no update, such as routine cleanings.
ALTER TABLE person ADD COLUMN no_updates INTEGER NOT NULL DEFAULT 0 CHECK (no_updates IN (0, 1));

ALTER TABLE visit ADD COLUMN time TEXT NOT NULL DEFAULT '';
-- What the person said about it. Empty until they do.
ALTER TABLE visit ADD COLUMN state TEXT NOT NULL DEFAULT '' CHECK (state IN ('', 'happened', 'cancelled'));
-- Empty follows the person who was seen.
ALTER TABLE visit ADD COLUMN tell TEXT NOT NULL DEFAULT '' CHECK (tell IN ('', 'yes', 'no'));
-- In the person's own words, for the update. The note stays private.
ALTER TABLE visit ADD COLUMN discussed TEXT NOT NULL DEFAULT '';
ALTER TABLE visit ADD COLUMN changes TEXT NOT NULL DEFAULT '';
ALTER TABLE visit ADD COLUMN plan TEXT NOT NULL DEFAULT '';
ALTER TABLE visit ADD COLUMN for_pcp TEXT NOT NULL DEFAULT '';
-- The calendar's own number for the appointment, so that a second import finds it.
ALTER TABLE visit ADD COLUMN calendar_id TEXT;
CREATE UNIQUE INDEX visit_by_calendar ON visit (calendar_id);

-- A test that was ordered at a visit, and the document with its result.
CREATE TABLE expected (
  id          INTEGER PRIMARY KEY,
  visit_id    INTEGER NOT NULL REFERENCES visit (id) ON DELETE CASCADE,
  what        TEXT NOT NULL CHECK (what <> ''),
  -- Where it was read. Empty when entered by the person.
  source_id   INTEGER REFERENCES document (id) ON DELETE SET NULL,
  page        INTEGER,
  result_id   INTEGER REFERENCES document (id) ON DELETE SET NULL,
  -- 1 when the person waits for it no longer.
  dropped     INTEGER NOT NULL DEFAULT 0 CHECK (dropped IN (0, 1)),
  added_at    TEXT NOT NULL,
  UNIQUE (visit_id, what)
) STRICT;

CREATE TABLE message (
  id           INTEGER PRIMARY KEY,
  -- 'handed' means copied for the portal, and nobody knows yet whether it was sent.
  state        TEXT NOT NULL CHECK (state IN ('draft', 'approved', 'handed', 'sent')),
  style        TEXT NOT NULL,
  -- As they were at the time.
  recipient_id INTEGER REFERENCES person (id) ON DELETE SET NULL,
  recipient    TEXT NOT NULL,
  practice     TEXT NOT NULL,
  portal       TEXT NOT NULL,
  subject      TEXT NOT NULL,
  body         TEXT NOT NULL,
  -- The text as Salus wrote it, to notice changes by hand.
  composed     TEXT NOT NULL,
  -- Of the text, the recipient and the files, when they were approved.
  fingerprint  TEXT,
  added_at     TEXT NOT NULL,
  sent_on      TEXT,
  reply_wanted INTEGER NOT NULL DEFAULT 0 CHECK (reply_wanted IN (0, 1)),
  reply_on     TEXT,
  reply_id     INTEGER REFERENCES document (id) ON DELETE SET NULL,
  reply_note   TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE message_visit (
  message_id INTEGER NOT NULL REFERENCES message (id) ON DELETE CASCADE,
  visit_id   INTEGER NOT NULL REFERENCES visit (id) ON DELETE CASCADE,
  PRIMARY KEY (message_id, visit_id)
) STRICT;

-- What the message was made of, and where each part came from.
CREATE TABLE message_line (
  message_id  INTEGER NOT NULL REFERENCES message (id) ON DELETE CASCADE,
  position    INTEGER NOT NULL,
  visit_id    INTEGER REFERENCES visit (id) ON DELETE CASCADE,
  part        TEXT NOT NULL,
  text        TEXT NOT NULL,
  -- 'document', 'you' or 'salus'
  origin      TEXT NOT NULL,
  document_id INTEGER REFERENCES document (id) ON DELETE SET NULL,
  page        INTEGER,
  used        INTEGER NOT NULL CHECK (used IN (0, 1)),
  -- Whether the approved text still held it.
  shared      INTEGER NOT NULL DEFAULT 0 CHECK (shared IN (0, 1)),
  PRIMARY KEY (message_id, position)
) STRICT;

CREATE TABLE message_file (
  message_id  INTEGER NOT NULL REFERENCES message (id) ON DELETE CASCADE,
  position    INTEGER NOT NULL,
  document_id INTEGER REFERENCES document (id) ON DELETE SET NULL,
  title       TEXT NOT NULL,
  sha256      TEXT NOT NULL,
  attached    INTEGER NOT NULL CHECK (attached IN (0, 1)),
  PRIMARY KEY (message_id, position)
) STRICT;

-- Copies outside the archive that were made to attach them, until they are removed.
CREATE TABLE message_copy (
  message_id INTEGER NOT NULL REFERENCES message (id) ON DELETE CASCADE,
  name       TEXT NOT NULL,
  PRIMARY KEY (message_id, name)
) STRICT;

CREATE TABLE message_event (
  id         INTEGER PRIMARY KEY,
  message_id INTEGER NOT NULL REFERENCES message (id) ON DELETE CASCADE,
  at         TEXT NOT NULL,
  what       TEXT NOT NULL
) STRICT;
