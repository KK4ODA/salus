# Technical experiments before Salus 0.1

Invented data only. The Windows parts run in GitHub Actions on Windows Server 2025, on every
push to an `experiments/` branch. The linked code is a test, not the application.

| # | Experiment | Result |
|---|---|---|
| 1 | [Block the main app's network](#1-network) | Works in an AppContainer. A firewall rule alone does not |
| 2 | [Read a hostile PDF in the restricted program](#2-hostile-pdf) | Works. 12 hostile files handled, 14 of 14 attack attempts refused |
| 3 | [Fill and lock a Cryptomator vault](#3-cryptomator-vault) | Works. Survived 20 of 20 forced crashes on Windows |
| 4 | Fetch data from Epic's public test patients | Not run. Needs an Epic app registration |
| 5 | [Garmin connector against a made-up server](#5-garmin-connector) | 14 of 14 tests pass. A real key has not been tried |
| 6 | [Signed installer in GitHub Actions](#6-installer) | Works with a test certificate. A release needs a public one |

## 1. Network

`windows/network.ps1` opens the real window five ways, tries to reach the internet from the
program and from the page inside it, and counts connections in Windows' own audit log.

| Way | Program got out | Window got out | Internet name looked up |
|---|---|---|---|
| Nothing | yes | yes | yes |
| Firewall rule for Salus | no | **yes** | **yes** |
| Firewall rule and browser settings | no | local network only | no |
| AppContainer | no | no | no |
| AppContainer and browser settings | no | no | no |

The window is drawn by WebView2, a separate Microsoft program that other apps share. A firewall
rule for Salus does not apply to it. With the browser settings it still sent device-discovery
packets to the local network.

**Design change:** the main app runs in an AppContainer without network permission. The firewall
rule and the browser settings stay as a second layer.

Not tested: opening and saving files, printing, and Windows Hello from inside the container.
A small helper outside it will probably have to do these.

## 2. Hostile PDF

`windows/sandbox/` starts the reader with no network, no access to the user's files, 512 MB of
memory, 20 seconds, and no right to start programs. The PDF goes in and the answer comes out
through pipes. PDFium 162 reads the file.

Twelve hostile files, including 1.5 GB packed into 1.5 MB, a page tree that contains itself and
one that tries to start a program, all ended within two seconds. An ordinary PDF read correctly
before and after.

A second program stands in for a reader that has been taken over. Each attempt works without the
restrictions and fails with them: reading and listing the user's files, writing to three places,
four kinds of connection, looking up a name, starting a program, reading Salus's memory, opening
the clipboard, and using 2 GB of memory.

Limit: this does not cover flaws in Windows itself.

## 3. Cryptomator vault

`vault/` uses Cryptomator's own library (cryptofs 2.9.0) to fill a vault, and kills the
program at a random moment. The vault opened after all 60 kills, and no finished file was lost.

| How files are written | Kills | Damaged files under their final name | Unfinished `.part` files |
|---|---|---|---|
| Straight to the final name | 30 | 22 | 0 |
| To a `.part` name, then renamed | 30 | 0 | 21 |

**Design change:** Salus writes to a `.part` name, then renames, and removes old `.part` files
when it next opens the vault.

`windows/vault/` repeats this on Windows with Cryptomator's command line program 0.7.1 and WinFsp.
The vault opens in about 1.6 seconds and locks at once, also while another program reads a file in
it. After 20 kills, all 229 finished files were whole, and the drive disappeared at once each time.

**Second design change:** a crash can leave an encrypted file with nothing in it, which Cryptomator
cannot read, replace or delete. Salus removes these before it opens the vault. They hold no data,
because even an empty document has a header.

Cryptomator is set up to end when Salus ends, so that the vault does not stay open. A crash of Salus
itself was not tested.

**To install:** Cryptomator's desktop app has no controls for other programs that I found, so
automatic filling needs its separate command line program and WinFsp installed as well.

Not tested: a power cut, and Dropbox syncing.
The library is AGPL. It is a test tool here and must not go into Salus, which is Apache-2.0.

To repeat: `mvn dependency:copy-dependencies -DoutputDirectory=lib`, then
`javac -cp "lib/*" -d out Vault.java`, then `python3 run.py safe 1` or `python3 run.py direct 1`.

## 5. Garmin connector

`garmin/` is a Rust client and an encrypted store. To repeat: `cargo test`.

The tests show that it:

- exchanges the key for a token once per sync, and renews it before it ends or after a refusal
- waits as long as Garmin asks, and stops until the next sync if that is over two minutes
- continues an interrupted sync without fetching finished days again
- fetches the last 7 days again, and keeps the earlier value when Garmin revises one
- leaves missing days and heart-rate gaps empty
- follows no redirects, and shows no key, token or answer in its errors
- leaves no readable health data in the database files

**Unproven:** the made-up server follows addresses and field names from public projects, not
from Garmin's own reference. Only a real key can confirm them. `garmin-trial` is for that. The
owner runs it on their own PC. It hides the key, saves nothing and prints field names only.

**For the design:** SQLCipher writes its own error lines to the console. Salus must turn that off
so that its log stays under Salus's control.

## 6. Installer

`windows/shell/` is a small Tauri app. `windows/installer.ps1` installs, uses and removes it.

- The installer and the first run both show the text of `DISCLAIMER.md`. There is no second copy.
- The installer cannot continue without *I Agree*, and the app cannot without the tick box.
- The app stores when the disclaimer was accepted and a fingerprint of its text. If the text
  changes, it asks again.
- Installing twice leaves one firewall rule. Removing the app removes the rule.

The certificate is made for each run and trusted only on that machine. Without one from a public
authority, Windows warns people who download Salus.
