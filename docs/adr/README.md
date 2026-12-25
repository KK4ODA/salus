# Decisions

| # | Decision | Because |
|---|---|---|
| 1 | Tauri 2, Rust and TypeScript | Small, one language for everything that touches records, and Windows already has the browser engine |
| 2 | One encrypted SQLite database, with the originals inside | One file to encrypt, copy and check. Names of files say nothing |
| 3 | The window runs in an AppContainer, with a helper outside | [The experiments](https://github.com/KK4ODA/salus/blob/experiments/windows/experiments/README.md) showed that a firewall rule leaves the browser engine online |
| 4 | A separate reader for each document | PDF files are the likeliest way for an attack to get in |
| 5 | Fixed rules, no AI, to read details | They run anywhere, can be explained, and propose nothing when unsure |
| 6 | Copies go into a Cryptomator vault through its command line program | The owner's Dropbox gets no readable file, and the copies open without Salus. Cryptomator's library is AGPL and cannot be part of Salus |
| 7 | No plain folder as an alternative to the vault | It would put readable records into Dropbox |
| 8 | A backup is one file, and counts only after it was read back | A backup nobody has opened is a hope |
| 9 | The recovery key is written by hand and checked by typing it | A printed or saved copy stays in queues and folders |
| 10 | No part goes online in 0.1 and 0.2 | A promise that is easy to test |
| 11 | The person sends each update by hand | A message to a physician cannot be taken back, and no messaging interface of FollowMyHealth was found |
| 12 | Drafts copy words from records, by fixed rules | A wrong sentence about health in the owner's name is worse than a missing one |
| 13 | "Copied" is a state of its own | Between copying and the person's answer, saying "sent" or "not sent" would be a guess |
| 14 | The helper writes to the clipboard | Only there can Salus mark text to stay out of the clipboard history and off other devices |
| 15 | Portals open in the person's own browser | The window needs no network, and never sees the portal's password |
| 16 | Garmin comes from its own Personal API and account export | The private interface of the website may stop at any time, and needs the account's password |
| 17 | The connector is a program of its own, and gets no records | It is the only part that is online. A flaw in it must not reach the archive |
| 18 | The key lies in Windows' Credential Manager | It must not travel with backups, and the window must not see it |
| 19 | Places, names of sessions and account numbers are removed before storing | Salus does not need them, and they say where someone lives |
| 20 | Daily values only in 0.3 | They answer most questions about months and years. Values by the minute need much more room and care |
| 21 | Comparisons show means and numbers of days, and no verdict | One person's days cannot show a cause |
