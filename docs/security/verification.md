# Verification

Each claim, and the test behind it. All tests use invented records and run on every push.

| Claim | Test |
|---|---|
| The window and the browser engine have no network | `tests/windows/installed.ps1` uses the installed app with Windows' connection audit switched on, and counts what left the PC. The [experiments](https://github.com/KK4ODA/salus/blob/experiments/windows/experiments/README.md) did the same while the window tried to get out |
| Every part of the window runs in the container | The same script asks Windows about each process |
| No readable record is on the disk | The script looks for words of the records, the password and the recovery key in every file that Salus made. `crates/dev/tests/archive.rs` does so for the archive, backups and report |
| A hostile document does no harm | `crates/helper/tests/reader.rs`: hostile files, and a reader that tries to do damage. Each attempt first succeeds without the container, so that a refusal means something |
| The window cannot leave the chosen places | Tests in `crates/dev/tests/archive.rs` and `crates/helper/src/names.rs` |
| An approval is for exact words, files and one recipient | `crates/dev/tests/updates.rs` changes each of them after the approval |
| Copied text carries the marks, and is cleared | `crates/helper/src/windows/clipboard.rs` on Windows, and `installed.ps1` with a whole update |
| A web address opens only after a Yes | `installed.ps1` answers No, then Yes. `names.rs` tests which addresses are refused |
| Copies to attach are removed again | `updates.rs` and `installed.ps1` |
| Backups can be restored, and damage is noticed | `archive.rs` restores one, and changes others |
| The vault is locked after filling | `crates/helper/tests/cryptomator.rs`, with the real Cryptomator |
| Salus locks with Windows | `installed.ps1` sends the message that Windows sends. A real lock and sleep are to be tried by hand |
| The window works by keyboard, with enough contrast | `app/ui/tests/window.test.mjs`, with axe, on every screen in light and dark |

## To try by hand before a release

- Lock Windows with Win L, and let the PC sleep, with Salus unlocked
- Share the screen with Salus open
- Copy an update with Windows' clipboard history switched on, and look at it with Win V
- Pull out the external drive during a backup
- Narrator through the first run and the inbox
- A display scaled to 150 and 200 percent
- Installing on a PC of someone else, with the signed installer
