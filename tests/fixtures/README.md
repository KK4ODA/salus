# Synthetic records

Every person, practice, number and result in `synthetic/` and `later/` is invented. The patient is Robin Vale.

`later/` holds what arrives after the first import: a pathology report, a calendar file, and a Garmin account export. `cargo run -p salus-dev --bin made-up-garmin -- FILE 2026-01-15 2026-12-18` writes the export again.

`node make.mjs` writes the documents again. It needs Playwright, which draws the PDF files.
Never put a real record here, not even with the names removed.
