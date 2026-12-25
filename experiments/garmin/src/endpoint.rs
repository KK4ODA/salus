//! The data types Salus asks for, their paths and the longest range per request.
//!
//! Paths and limits come from three public projects that use the API. Garmin's
//! own reference has not been checked yet.

use time::{macros::date, Date, Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint {
    DailySummary,
    Sleep,
    Hrv,
    HeartRate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub from: Date,
    pub to: Date,
}

impl Endpoint {
    pub const ALL: [Endpoint; 4] = [
        Endpoint::DailySummary,
        Endpoint::Sleep,
        Endpoint::Hrv,
        Endpoint::HeartRate,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Endpoint::DailySummary => "daily_summary",
            Endpoint::Sleep => "sleep",
            Endpoint::Hrv => "hrv",
            Endpoint::HeartRate => "heart_rate",
        }
    }

    pub fn max_days(self) -> i64 {
        match self {
            Endpoint::DailySummary => 365,
            Endpoint::Sleep => 31,
            // Reported as 180 and as 365 days, so the shorter range is used.
            Endpoint::Hrv => 180,
            Endpoint::HeartRate => 1,
        }
    }

    pub fn path(self, w: Window) -> String {
        let (from, to) = (w.from, w.to);
        match self {
            Endpoint::DailySummary => {
                format!("/usersummary-service/v2/dailysummaries?startDate={from}&endDate={to}")
            }
            Endpoint::Sleep => format!(
                "/sleep-service/sleep/dailySleepSummariesByDate?startDate={from}&endDate={to}"
            ),
            Endpoint::Hrv => format!("/hrv-service/hrv/daily/{from}/{to}"),
            Endpoint::HeartRate => format!("/wellness-service/wellness/dailyHeartRate?date={from}"),
        }
    }

    /// Splits a range into requests, newest first.
    ///
    /// Boundaries are counted from a fixed day, so that a sync on another day
    /// asks for the same older windows and can skip the finished ones.
    pub fn windows(self, from: Date, to: Date) -> Vec<Window> {
        const ANCHOR: Date = date!(2000 - 01 - 01);
        let size = self.max_days();
        let mut out = Vec::new();
        let mut end = to;
        while end >= from {
            let offset = (end - ANCHOR).whole_days().rem_euclid(size);
            let start = (end - Duration::days(offset)).max(from);
            out.push(Window {
                from: start,
                to: end,
            });
            end = start - Duration::days(1);
        }
        out
    }
}
