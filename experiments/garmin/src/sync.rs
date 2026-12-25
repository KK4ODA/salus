//! Fetches what is missing, and the last seven days again.

use crate::{
    client::{self, Client, Clock},
    endpoint::Endpoint,
    extract,
    store::Store,
};
use time::{Date, Duration};

/// Garmin changes recent sleep and HRV values after the fact.
const REPEAT_DAYS: i64 = 7;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Garmin(#[from] client::Error),
    #[error("Salus could not save to its database.")]
    Store(#[from] rusqlite::Error),
}

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub fetched: usize,
    pub skipped: usize,
    /// Data types Garmin refused. The others are still fetched.
    pub refused: Vec<(&'static str, client::Error)>,
}

pub fn run<C: Clock>(
    client: &mut Client<C>,
    store: &mut Store,
    from: Date,
    today: Date,
    fetched_at: i64,
) -> Result<Report, Error> {
    let settled = today - Duration::days(REPEAT_DAYS);
    let mut report = Report::default();
    'types: for e in Endpoint::ALL {
        // The recent days are asked for apart, so older windows keep the same limits.
        let mut windows = e.windows((settled + Duration::days(1)).max(from), today);
        windows.extend(e.windows(from, settled));
        for w in windows {
            if store.is_finished(e, w)? {
                report.skipped += 1;
                continue;
            }
            let body = match client.get(&e.path(w)) {
                Ok(b) => b,
                // These concern one data type. Anything else would stop the others too.
                Err(err @ (client::Error::Forbidden | client::Error::Status(400..=499))) => {
                    report.refused.push((e.name(), err));
                    continue 'types;
                }
                Err(err) => return Err(err.into()),
            };
            let json = if body.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::from_slice(&body).map_err(|_| client::Error::BadAnswer)?
            };
            let series = (e == Endpoint::HeartRate)
                .then(|| extract::heart_rate(&json))
                .flatten();
            store.save(
                e,
                w,
                &body,
                fetched_at,
                &extract::readings(e, &json),
                series.as_ref(),
                w.to <= settled,
            )?;
            report.fetched += 1;
        }
    }
    Ok(report)
}
