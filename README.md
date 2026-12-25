# Salus

**Your health. Your history. Your data.**

> [!IMPORTANT]
> **Salus does not provide medical advice and must not be relied upon in an emergency.** It is not a substitute for professional medical judgment, diagnosis, or treatment, and the information it shows may be incomplete or wrong. Check anything important against the original record. Read the full [Medical and Software Disclaimer](DISCLAIMER.md) before using Salus.

Salus is a planned personal health records application for Windows. It is meant to bring medical records, test results, appointments, notes, and wearable data together in one encrypted archive on your own computer.

## Status

Salus is in the design stage. There is no application to download or install yet, and everything below describes what is planned.

## Planned features

- **Medical archive:** import and search medical documents, with every extracted result linked to its original source.
- **Care coordination:** track doctors, appointments, and follow-ups, and prepare updates for a primary care physician.
- **Wearable data:** view Garmin measurements alongside clinical history.
- **Patient portals:** bring in records from portals where they allow it.

The first release will cover the archive. Care coordination, Garmin, and portals are planned to follow in that order.

## Privacy by design

These are requirements for the application:

- Medical documents are processed, indexed, and searched on your computer.
- Medical information is never sent to a cloud AI service. Any AI feature is optional and runs locally.
- Databases and document archives are encrypted.
- There is no telemetry, usage tracking, or remote crash reporting.
- Network access is limited to the services you connect, and an offline mode turns it off.

## Contributing

This repository is public. Never put real medical information, credentials, or personal details in code, tests, issues, or pull requests. Use synthetic data only.

## License

Salus is licensed under the [Apache License, Version 2.0](LICENSE). See also the [disclaimer](DISCLAIMER.md).
