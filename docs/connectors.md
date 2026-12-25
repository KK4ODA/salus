# Connections to other programs

Version 0.2 connects to no online service. It works with programs on the same PC.

## Obsidian

Salus reads one note, when you choose it. It understands headings with a name, lists of `Label: value`, and tables. A section named after a specialty gives it to the people below. The reading rules are in `crates/core/src/note.rs`, and an example is `tests/fixtures/synthetic/My doctors.md`. Salus never writes to Obsidian.

## Cryptomator

Salus starts Cryptomator's command line program to open the vault as a drive, copies files, and ends it. The vault's password goes through a pipe, never through the command line. If Salus stops for any reason, Windows ends Cryptomator with it.

Files are written under a `.part` name and then renamed, so that a crash cannot leave half a document under its real name. A crash can also leave an encrypted file with nothing in it, which Cryptomator can neither read nor delete. Salus removes those before it opens the vault. The [experiments](https://github.com/KK4ODA/salus/blob/experiments/windows/experiments/README.md) measured both.

## Calendars

Salus reads one ICS file when you choose it, and shows entries that name someone on your care team or sound like a medical appointment. Times with a zone are shown as they stand in the file, world time in the zone of this PC. Of a series, only the first date is read. The rules are in `crates/core/src/calendar.rs`.

## Patient portals

Salus opens the portal's address in your browser after you allowed it. It does not sign in, fill in or read anything there.

## Later

Each online service will be a separate small program in its own container, with permission for its own addresses only. It gets no access to the archive, and hands over what it fetched. See the [roadmap](roadmap.md).
