# Privacy

Salus has no servers and no accounts. Its makers receive nothing.

## What it stores, and where

| What | Where | Readable without your password |
|---|---|---|
| Documents, their text and details, care team, visits, settings, vault password | One encrypted database in `AppData\Local\Packages\Salus.Archive` | No |
| The encrypted archive key, and when you accepted the disclaimer | Beside it | Yes. Neither says anything about your health |
| Which folders you chose for import, backup and vault | `AppData\Local\Salus\places.json` | Yes |
| Backups | The folder you chose | Only the date, the version and the size |
| Copies of filed documents | Your Cryptomator vault | No, but with the vault's password |

`AppData` is the hidden folder in your Windows user folder.

## What it sends

Nothing. This version has no part that goes online, and Windows blocks the window from trying. If your backup folder or vault lies in Dropbox, Dropbox uploads the encrypted files.

## AI

Salus does not use any. Titles, dates, kinds and people are proposed by fixed rules that run on your PC.

## What it notes about itself

The archive keeps a list of events such as *Unlocked* or *Backup made and tested*, without any detail from your records. You can read it under *Privacy and security*.

## Removing everything

Uninstalling leaves the archive. To delete it, delete `AppData\Local\Packages\Salus.Archive` and `AppData\Local\Salus`, then your backups and the `Salus` folder in the vault.
