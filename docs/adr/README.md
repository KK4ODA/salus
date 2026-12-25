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
| 10 | No part goes online in 0.1 | A promise that is easy to test |
