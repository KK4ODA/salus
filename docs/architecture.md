# Architecture

Salus is one program that starts itself twice, and a small reader.

```
You ── Salus.exe, the helper ───────── Windows dialogs, chosen folders, Cryptomator
          │ two pipes        └─ salus-reader.exe    container: no network, no files
       Salus.exe, the window ──────── the encrypted archive
          container: no network, only its own folder
```

**The window** holds the archive and shows it. Windows runs it in an AppContainer without any capability, so it can open neither connections nor files outside its own folder. The interface is TypeScript in WebView2, and calls the core through one command.

**The helper** does what a container cannot. It answers the questions listed in `crates/link/src/lib.rs`, and no others. The window never names a path. It names a *place* that you chose in a Windows dialog, or a token for a file that you picked. Each place has its own rules: only backups go into the backup folder, nothing is written to the import folder.

**The reader** gets one document through a pipe and answers with its words or a picture of one page. PDFium and the picture decoders run only there. It ends after one answer.

## The archive

One SQLite database, encrypted by SQLCipher, holds the originals as well as their text and details. See `crates/core/src/schema.sql`.

- A random key encrypts the database. The key is stored twice, wrapped by the password and by the recovery key, with Argon2id and XChaCha20-Poly1305.
- A document's details are a list of statements: what was read, on which page, from which words, and what you changed. The latest one counts, and none is lost.
- Search uses SQLite's full text index, one entry per page.

A backup is a copy of the encrypted database behind a short header with the wrapped keys. Salus reads it back from its place, opens it, and compares the fingerprint of every original.

## How a document comes in

1. The helper reads a picked file and passes it through the pipe in pieces.
2. The core recognises the format by its content and looks for the same fingerprint.
3. The reader returns the words of each page.
4. Fixed rules propose a title, date, kind and person. If two dates compete, they propose none.
5. The document waits in the inbox until you file it.

## An update for the primary care physician

`crates/core/src/updates.rs` finds what there is to tell, and `updates/step.rs` holds the way of one message: *draft*, *approved*, *handed* (copied, and nobody knows yet whether it was sent), *sent* (the person said so).

- Statements are copied from passages under known headings and from rows of laboratory reports with a value, a unit and a reference range (`extract.rs`). What the rules do not understand is left to the attached report.
- An approval stores a fingerprint of the words, the recipient and the files. Copying checks it again.
- A line that an earlier message held is not offered again. A result counts once for each report.
- The helper writes to the clipboard, asks before it opens a web address that it does not know, and puts copies to attach into a folder of their own.

## Tests

`crates/dev` runs the real core and helper on Linux, with a stand-in for the Windows dialogs and the vault. `app/ui/tests` drives the real window against it. On Windows, `tests/windows/installed.ps1` installs Salus and uses it.
