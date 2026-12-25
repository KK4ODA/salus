# Privacy

Salus has no servers and no accounts. Its makers receive nothing.

## What it stores, and where

| What | Where | Readable without your password |
|---|---|---|
| Documents, their text and details, care team, visits, updates, measurements, settings, vault password | One encrypted database in `AppData\Local\Packages\Salus.Archive` | No |
| The encrypted archive key, and when you accepted the disclaimer | Beside it | Yes. Neither says anything about your health |
| Which folders you chose for import, backup and vault | `AppData\Local\Salus\places.json` | Yes |
| Which portal addresses you allowed Salus to open | `AppData\Local\Salus\sites.json` | Yes |
| Files to attach to a message, when you ask for them | The folder you chose, until you choose *Remove the copies* | **Yes** |
| The Garmin key, if you entered one | Windows' Credential Manager, as *Salus: Garmin personal key* | Yes, for programs under your Windows account |
| Backups | The folder you chose | Only the date, the version and the size |
| Copies of filed documents | Your Cryptomator vault | No, but with the vault's password |

`AppData` is the hidden folder in your Windows user folder.

## What it sends

Nothing about your health. Windows blocks the window, which holds your records, from going online.

If you connect Garmin, a separate small program asks Garmin's server for your measurements. It sends your key, the kinds of measurements and the days. Garmin therefore learns when Salus asks, and your internet address. Without a key that program never runs. Reading an account export needs no network at all.

If your backup folder or vault lies in Dropbox, Dropbox uploads the encrypted files.

## What it takes from Garmin

Values for each day and night, and exercise sessions with their time, kind, length and heart rate. Places, routes, names of sessions, your name and account numbers are removed before anything is stored. The ZIP file of the export stays where you saved it, and it does hold your places.

## Updates for your physician

Salus does not send updates to your physician. You copy the text and send it in your portal. When you choose *Open portal*, Salus gives the web address to Windows, which opens it in your browser, and asks you first. Nothing from your records is in that address.

Copied text lies on the Windows clipboard, where other programs can read it. Salus clears it after five minutes, or when it closes, and marks it so that Windows keeps it out of the clipboard history and off your other devices.

## AI

Salus does not use any. Titles, dates, kinds and people are proposed by fixed rules that run on your PC.

## What it notes about itself

The archive keeps a list of events such as *Unlocked* or *Backup made and tested*, without any detail from your records. You can read it under *Privacy and security*.

## Removing everything

Uninstalling leaves the archive. To delete it, delete `AppData\Local\Packages\Salus.Archive` and `AppData\Local\Salus`, then your backups and the `Salus` folder in the vault. If you connected Garmin, choose *Disconnect* first, or remove the key in the Credential Manager, and delete the key in Garmin Connect.
