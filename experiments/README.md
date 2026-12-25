# Technical experiments before Salus 0.1

Run on 24 December 2026 (US Eastern) on Linux, with invented data only.

| # | Experiment | Result |
|---|---|---|
| 1 | Block the main app's network on Windows | Not run. Needs Windows |
| 2 | Read a hostile PDF in the restricted program | Not run. Needs Windows |
| 3 | Fill and lock a Cryptomator vault, including after a crash | Vault format: works. Opening it from Salus on Windows: not run |
| 4 | Fetch data from Epic's public test patients | Not run. Needs an Epic app registration, and the test server is blocked from here |
| 5 | Garmin connector against a made-up server | 14 of 14 tests pass. A real key has not been tried |
| 6 | Signed installer in GitHub Actions | Not run. Needs the repository |

## 3. Cryptomator vault

`vault/` uses Cryptomator's own library (cryptofs 2.9.0) to fill a vault, and kills the
program at a random moment. The vault opened after all 60 kills, and no finished file was lost.

| How files are written | Kills | Damaged files under their final name | Unfinished `.part` files |
|---|---|---|---|
| Straight to the final name | 30 | 22 | 0 |
| To a `.part` name, then renamed | 30 | 0 | 21 |

**Design change:** Salus writes to a `.part` name, then renames, and removes old `.part` files
when it next opens the vault.

Limits: this kills the program, not the power. It does not cover the Windows drive that the
Cryptomator app creates, Dropbox syncing, or how Salus unlocks and locks the vault.
The library is AGPL. It is a test tool here and must not go into Salus, which is Apache-2.0.

To repeat: `mvn dependency:copy-dependencies -DoutputDirectory=lib`, then
`javac -cp "lib/*" -d out Vault.java`, then `python3 run.py safe 1` or `python3 run.py direct 1`.

## 5. Garmin connector

`garmin/` is a Rust client and an encrypted store. To repeat: `cargo test`.

The tests show that it:

- exchanges the key for a token once per sync, and renews it before it ends or after a refusal
- waits as long as Garmin asks, and stops until the next sync if that is over two minutes
- continues an interrupted sync without fetching finished days again
- fetches the last 7 days again, and keeps the earlier value when Garmin revises one
- leaves missing days and heart-rate gaps empty
- follows no redirects, and shows no key, token or answer in its errors
- leaves no readable health data in the database files

**Unproven:** the made-up server follows addresses and field names from public projects, not
from Garmin's own reference. Only a real key can confirm them. `garmin-trial` is for that. The
owner runs it on their own PC. It hides the key, saves nothing and prints field names only.

**For the design:** SQLCipher writes its own error lines to the console. Salus must turn that off
so that its log stays under Salus's control.
