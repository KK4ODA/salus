# Changelog

## 0.3.0, not released yet

Measurements from Garmin beside the clinical history.

- Reads the ZIP file that Garmin makes of a whole account. Reading a newer one adds only what is new
- Fetches new days with a personal key, through a separate program in its own container, and goes on where it stopped
- Health trends: heart, sleep, stress and recovery, activity, weight and exercise, as charts and tables
- Means before and after a visit, a procedure, a hospital stay or a day that you mark
- Shows which days are missing, and keeps the earlier value when Garmin corrects one
- Not tried yet with a real Garmin key or a real export, only with invented ones
- The database gets a new version. Salus 0.2 cannot open an archive that 0.3 has opened, so keep a backup from before

## 0.2.0, not released yet

Updates for the primary care physician after a specialist visit.

- Drafts from filed summaries and results, in four styles or your own template, with the source of each statement
- Approval of exact words, files and recipient. Any change asks again
- Copying for the portal, copies of files to attach (as they are or as pictures), and a record of what you sent
- Tests that a visit ordered, and a follow-up message when a result arrives
- Your own notes after a visit
- Visits from a calendar file (ICS)
- The database gets a new version. Salus 0.1 cannot open an archive that 0.2 has opened, so keep a backup from before

## 0.1.0, not released yet

The first version: the medical archive.

- Import by hand or from a watched folder, with an inbox to look over what Salus read
- Document library with search inside documents
- Care team, with import from one Obsidian note, and visits
- Checked daily backups, a second copy on an external drive, restore, and export
- Copies of filed originals in a Cryptomator vault
- Password, recovery key, and locking with Windows
- The window and the document reader each run in a Windows container without network access
