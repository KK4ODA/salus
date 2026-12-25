# Security

## Reporting a problem

Use [a private report](https://github.com/KK4ODA/salus/security/advisories/new) on GitHub. Do not open a public issue, and do not include real medical information. The problem report in *Privacy and security* holds only versions, counts and event codes, and you see all of it before you save it.

## What Salus protects

| If | Then |
|---|---|
| Someone takes the PC or its disk while Salus is locked | They get encrypted files. Guessing the password costs 128 MB of memory for each try |
| Someone gets a backup, for example from Dropbox | The same |
| A document attacks the program that reads it | That program has no network, no files, and ends after a minute |
| The window itself is taken over | It has no network and no files of yours. It can reach the open archive, the files you pick, and the folders you chose, each only for its purpose |
| The program that talks to Garmin is taken over | It has your Garmin key, but no records and no files of yours |
| Salus or the PC crashes | Finished files are whole. The vault does not stay open |
| A backup is damaged | Salus notices when it makes the backup and before it restores one |

## What it does not protect

- **An unlocked archive.** A harmful program under your Windows account can read the screen, the keyboard and Salus's memory.
- **The Garmin key.** Programs under your Windows account can read it. It opens the measurements in your Garmin account until it ends or you delete it there.
- **Copies outside Salus**: what you save, export or print, and the files you imported, which stay where they were.
- **A lost password and a lost recovery key.** Nobody can open the archive then.
- **Flaws in Windows**, in its containers or in WebView2.
- **Who made the installer.** It is not signed yet. Take it only from this repository.

The [threat model](docs/security/threat-model.md) has the details, and [verification](docs/security/verification.md) says which test stands behind each claim.

## Versions

Only the latest version gets fixes.
