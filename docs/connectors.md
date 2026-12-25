# Connections to other programs

Version 0.3 connects to one online service, Garmin, and only with your key. Everything else happens on the same PC.

## Garmin

Two ways bring measurements in, and both can be used together.

| | Account export | Connection with a key |
|---|---|---|
| Reaches back | Everything in the account | From a day you choose, one year at first |
| New days | When you ask Garmin for another export | By themselves, every six hours while Salus is open |
| Needs the network | No | Yes |
| Offered by Garmin | Yes, but the files inside are not described | Yes, as the [Personal API](https://developer.garmin.com) for one's own data |

| Measurement | Export | Key |
|---|---|---|
| Resting, lowest and highest heart rate, steps, distance, active minutes, stress, Body Battery | Yes | Yes |
| Time asleep and its stages, sleep score, breathing | Yes | Yes |
| When you fell asleep and woke up, heart rate asleep, naps | No | Yes |
| Oxygen asleep | If the file has it | Yes |
| Heart rate variability at night | Yes, in newer accounts | Yes |
| Weight | Yes | Yes |
| Body fat | If the file has it | Yes |
| VO2 max for running and walking | Yes | Yes |
| Exercise sessions: day, kind, length, distance, heart rate | Yes | Yes |
| Heart rate by the minute, course of a night, recordings of sessions | Not read | Not read |
| Blood pressure and other values entered by hand | Not read | Not read |

"Yes" says what the rules look for. Your watch may not measure all of it.

**Not proven yet.** All of this was tested with invented data only. The addresses are those of Garmin's own published client ([garmin-connect-personal-api-python](https://pypi.org/project/garmin-connect-personal-api-python/) 1.1.0). A test on Windows reaches Garmin's server with a made-up key and is refused, as it should be. Nobody has yet used a real key or a real export with Salus. The names inside the export come from public projects that read it, and the answer for VO2 max is a guess from them. If a kind stays empty after the first real sync, the reading rules in `crates/core/src/garmin/read.rs` are the place to look.

**The key** is made at `connect.garmin.com/app/settings/personalApiToken`. It lasts between 30 days and a year, and is shown once. Salus gives it to Windows' Credential Manager and exchanges it for access that lasts a day. To end it, delete it on the same page.

**When something is wrong**

| Salus says | It means |
|---|---|
| Needs a new key | Garmin refused the key: it ended, was deleted, or was copied incompletely |
| Garmin could not be reached | No connection, or a firewall or proxy in between. Salus does not use proxies |
| Garmin asked Salus to wait | Too many requests. Salus tries again an hour later |
| Garmin answered in a way that Salus does not understand | Garmin has a fault, or changed something. What is in the archive stays |
| Garmin does not give Salus these with your key | Garmin refused one kind and gave the others |

Salus does not use the private interface of the Garmin Connect website, nor your Garmin password.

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

Each further online service will be a separate small program in its own container, like the one for Garmin. It gets no access to the archive, and hands over what it fetched. See the [roadmap](roadmap.md).
