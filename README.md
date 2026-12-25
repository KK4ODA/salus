# Salus

**Your health. Your history. Your data.**

> [!IMPORTANT]
> **Salus does not provide medical advice and must not be relied upon in an emergency.** It is not a substitute for professional medical judgment, diagnosis, or treatment, and the information it shows may be incomplete or wrong. Check anything important against the original record. Read the full [Medical and Software Disclaimer](DISCLAIMER.md) before using Salus.

Salus is a personal health records application for Windows. It brings medical records into one encrypted archive on your own computer.

![The Salus inbox with a visit summary, and beside it the details that Salus read from it. All records shown are invented.](docs/pictures/inbox.png)

## What version 0.3 does

- **Import.** PDF files, photos, plain text and records in XML, chosen by hand or from a folder that Salus watches. Other files are kept, but not shown.
- **File.** Salus proposes a title, date, kind and person with fixed rules, and shows the words it read them from. You decide.
- **Search.** Finds words on every page that has text.
- **Care team and visits.** Read from one Obsidian note after you have reviewed it, or entered by hand. One person can be your primary care physician.
- **Tell your primary care physician.** After a specialist visit, Salus drafts a message from the filed records and shows where each statement comes from. You change it, approve it, copy it into your portal and send it yourself. Later results become a short follow-up.
- **Garmin.** Reads the export of your account, and fetches new days with a key that you make. Charts over time, and means before and after a visit or a day that you mark, always with the number of days behind them.
- **Back up and restore.** One encrypted file a day, opened again and checked each time.
- **Readable copies.** Filed originals go into a Cryptomator vault that you own, and can be opened without Salus.
- **Lock.** With a password, after ten minutes without use, and when Windows locks or sleeps.

It does not read words in scans and photos, draw charts of laboratory results, send anything about you, or connect to portals, mail or online calendars. [The roadmap](docs/roadmap.md) says what comes next.

## Installing

Salus needs Windows 10 or 11, 64-bit. There is no public release yet: the installer is not signed, so Windows warns about it. Each run of the [checks](../../actions/workflows/checks.yml) builds one, attached at the bottom of its page as *Salus installer, not signed*.

[The guide](docs/guide.md) covers the first run, updates for your physician, Garmin, backups and the Cryptomator vault.

## Privacy

- Records are read, indexed and searched on your computer, in a program that Windows keeps off the network.
- No AI service, no telemetry, no crash reports, no update check.
- One small separate program can go online, only to Garmin, and only after you gave it a key. It gets the key and the days to ask for, and nothing from your records.
- The archive, its backups and the vault are encrypted. Files that you save to attach them to a message are not, and Salus reminds you to remove them.

[PRIVACY.md](PRIVACY.md) says what is stored where. [SECURITY.md](SECURITY.md) says what Salus protects against, what it does not, and how each claim is tested.

## Building

You need Rust, Node 22, and on Windows Visual Studio's C++ tools and Strawberry Perl.

| To do | Run |
|---|---|
| Test the archive | `cargo test`, with `libpdfium.so` from [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) in `target/debug` |
| Work on the window without Windows | `npm ci && npm run build` in `app/ui`, then `cargo run -p salus-dev -- /tmp/invented app/ui/dist 4700` |
| Build the installer, on Windows | `app/build.ps1` |

[How it is built](docs/architecture.md), [how it looks](docs/design.md), and [why](docs/adr/README.md).

## Contributing

This repository is public. Never put real medical information, credentials, or personal details in code, tests, issues, or pull requests. Use synthetic data only.

## License

Salus is licensed under the [Apache License, Version 2.0](LICENSE). See also the [disclaimer](DISCLAIMER.md).
