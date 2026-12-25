# Using Salus

## The first run

1. Read the disclaimer and accept it.
2. Choose a password of at least 12 characters. Several unrelated words work well.
3. Write the recovery key on paper, twice, and type it once to check your copy. Salus does not show it again.

If you lose the password, the recovery key opens the archive. If you lose both, nobody can.

## Bringing records in

Choose **Import**, and select as many files as you like. They wait in the **Inbox**, where Salus shows the title, date, kind and person it read, and where. Correct what is wrong, then choose **File document**. *File complete ones* files every document that has a date and a kind and is not a possible double.

| Kind of file | What Salus does |
|---|---|
| PDF with text, plain text, HTML, XML records (CCD) | Shows it, searches its words |
| Photo or scan: JPEG, PNG, TIFF, PDF without text | Shows it. Search finds only the details you enter |
| Word and other formats | Keeps it. Save a copy to open it |
| ZIP | Refuses it. Extract it first |

An **import folder** saves the choosing: Salus takes new files from it while unlocked, and never changes or deletes them.

## Your care team from Obsidian

Under **Care team**, choose the one note that lists your physicians. Salus reads headings, lists and tables, then shows what it found. Nothing is added before you confirm. Salus reads only this note, and only when you choose it. It never writes to it.

## Backups

Under **Backup and archive**, choose a folder for the daily backup. A folder in Dropbox also survives the loss of the PC. Add an external drive that you keep elsewhere.

Try a restore once, before you need it: lock Salus, choose **Restore a backup**, and pick the latest file. The archive you had is set aside, not deleted.

## Copies in a Cryptomator vault

This gives you the originals as ordinary files in Dropbox, encrypted, that open on any device with Cryptomator.

1. Install [WinFsp](https://winfsp.dev) and unpack [Cryptomator's command line program](https://github.com/cryptomator/cli/releases) to a folder that stays.
2. Make a vault with the Cryptomator app, inside Dropbox.
3. In Salus, choose `cryptomator-cli.exe`, then the vault's folder, then enter its password.

Lock the vault in the Cryptomator app while Salus fills it. Salus opens the vault for the time it takes to copy, and locks it again.
