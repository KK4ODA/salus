//! What the helper and the Garmin connector say to each other, over the
//! connector's standard input and output.

use crate::Trouble;
use serde::{Deserialize, Serialize};

/// The kinds of measurements that Salus asks Garmin for. The connector knows the
/// address of each. The window cannot name one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Daily,
    Sleep,
    Hrv,
    Weight,
    Vo2max,
    Exercise,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Daily,
        Kind::Sleep,
        Kind::Hrv,
        Kind::Weight,
        Kind::Vo2max,
        Kind::Exercise,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Daily => "daily",
            Kind::Sleep => "sleep",
            Kind::Hrv => "hrv",
            Kind::Weight => "weight",
            Kind::Vo2max => "vo2max",
            Kind::Exercise => "exercise",
        }
    }
}

/// One kind over some days, both ends included, as `2026-11-19`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Want {
    pub kind: Kind,
    pub from: String,
    pub to: String,
}

/// The most that one order may ask for.
pub const MOST_WANTS: usize = 12;

impl Want {
    /// Whether the days are only days. They become part of an address.
    pub fn is_plain(&self) -> bool {
        let day = |d: &str| {
            let b = d.as_bytes();
            let number = |at: std::ops::Range<usize>| -> Option<u32> {
                b.get(at.clone())?.iter().all(u8::is_ascii_digit).then(|| {
                    b[at]
                        .iter()
                        .fold(0, |n, digit| n * 10 + u32::from(digit - b'0'))
                })
            };
            b.len() == 10
                && b[4] == b'-'
                && b[7] == b'-'
                && number(0..4).is_some_and(|y| (2000..2100).contains(&y))
                && number(5..7).is_some_and(|m| (1..=12).contains(&m))
                && number(8..10).is_some_and(|d| (1..=31).contains(&d))
        };
        day(&self.from) && day(&self.to) && self.from <= self.to
    }
}

/// Access for one day, which Garmin gives in exchange for the key.
#[derive(Clone, Serialize, Deserialize)]
pub struct Token {
    pub value: String,
    /// Seconds since 1970.
    pub ends: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Order {
    pub key: String,
    pub token: Option<Token>,
    pub wants: Vec<Want>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// What Garmin answered, word for word. Empty when it has nothing.
    Body(String),
    /// Garmin does not give this to this account.
    Refused,
}

#[derive(Serialize, Deserialize)]
pub struct Report {
    pub token: Option<Token>,
    /// In the order of the wants. Fewer when something came between.
    pub parts: Vec<Part>,
    pub stopped: Option<Trouble>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_only_days() {
        let want = |from: &str, to: &str| Want {
            kind: Kind::Daily,
            from: from.into(),
            to: to.into(),
        };
        assert!(want("2026-11-01", "2026-11-28").is_plain());
        for (from, to) in [
            ("2026-11-28", "2026-11-01"),
            ("2026-11-1", "2026-11-28"),
            ("2026-11-01", "2026/11/28"),
            ("2026-11-01", "2026-11-2é"),
            ("../../x-yz", "2026-11-28"),
            ("1026-11-01", "2026-11-28"),
            ("", ""),
        ] {
            assert!(!want(from, to).is_plain(), "{from} {to}");
        }
    }
}
