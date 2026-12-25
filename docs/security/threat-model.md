# Threat model

## What is worth protecting

The documents, what they say, and even their names, which can give away a diagnosis. Also the password, the recovery key and the vault's password.

## Who might attack, and what stands in the way

| Attack | Protection | What remains |
|---|---|---|
| Reading the disk, a stolen PC, a repair shop | SQLCipher encryption. Argon2id with 128 MiB and 3 rounds before each guess | A weak password. Memory written to the page file or to hibernation, unless the disk is encrypted too. Turn on BitLocker |
| Reading Dropbox | Backups and the vault are encrypted before they reach it | The number, size and times of files |
| A PDF or picture that attacks its reader | The reader runs in a container: no network, no files, no other programs, no clipboard, 1 GB of memory, one minute | A flaw in Windows. The reader could also return wrong words, as could a wrong document |
| A document that attacks the window | The window shows words as text and pages as pictures. It runs no code from documents. A content policy forbids all other code | |
| A taken-over window | No network and no files beyond its own folder. The helper answers a short list of questions and never takes a path | It can show, change or delete what is in the open archive, and write backups, vault copies, files to attach and text on the clipboard. It can open a web address only after you allowed that address, and one without a question mark or other room for hidden words |
| Another program on the PC | It cannot read a locked archive. Screenshots show an empty window while the archive is open | It can read the keyboard, Salus's memory and picked files. Windows does not separate programs of one user |
| Someone at the unlocked PC | Salus locks after ten minutes, and with Windows | Those minutes |
| Changing the archive or a backup | SQLCipher detects changed pages. A backup's fingerprint and every original's fingerprint are checked | An older backup can be put in place of a newer one. Restore shows its date |
| A changed library in the build | Versions are locked, and PDFium is checked against a fixed fingerprint | Trust in those who publish them |
| A false installer | None yet | The installer is not signed |

## Updates for a physician

| Risk | Protection | What remains |
|---|---|---|
| A message goes to the wrong person | You confirm the recipient, and again after any change to the name, practice or portal | Choosing the wrong recipient in the portal |
| Something goes out that you did not mean to share | Only filed records are used, each statement can be left out, and the approval is for exact words and files | What you overlook |
| A wrong statement | Words are copied, with their source. Nothing is summarised | A wrong record, or a passage without its context |
| The clipboard | Marked to stay out of the history and off other devices, cleared after five minutes and at closing | Any program can read it until then, and may ignore the marks |
| Copies to attach | One folder of their own, listed until you remove them. A warning if the folder looks like a cloud folder | They are not encrypted, and deleted files can be recovered |
| Telling twice, or never | After copying, Salus asks what happened and prepares nothing more until you answer | A wrong answer |

## Choices worth knowing

- The vault's password is kept inside the encrypted archive, so that filling the vault needs no typing. Whoever opens the archive can open the vault.
- Changing the password does not change older backups. They open with the password they were made with.
- A restore keeps the replaced archive, still encrypted, in `replaced-…` beside the new one.
- Salus cannot clear the memory of the browser engine. Locking empties the window, but parts may stay in memory until Salus is closed.
