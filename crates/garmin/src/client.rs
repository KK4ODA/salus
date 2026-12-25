//! The network side. It knows one host, follows no redirects and only reads.

use salus_link::{Kind, Part, Token, Trouble, Want};
use std::time::Duration;
use ureq::{http::Response, Agent, Body};
use zeroize::Zeroizing;

const GARMIN: &str = "https://personal.connectapi.garmin.com";
const TOKEN_PATH: &str = "/personalapitoken-service/personal-api/personal-api-key/token";
const TOKEN_LASTS: u64 = 24 * 3600;
const RENEW_BEFORE: u64 = 3600;
const ATTEMPTS: u32 = 3;
/// A longer wait than this ends the visit. Salus comes back later.
const LONGEST_WAIT: Duration = Duration::from_secs(20);
/// Between two requests, to be a light guest.
const PAUSE: Duration = Duration::from_millis(500);
const LARGEST: u64 = 32 << 20;
/// Garmin gives exercise sessions in pages.
const SESSIONS: usize = 100;

/// Time, replaceable in tests.
pub trait Clock {
    /// Seconds since 1970.
    fn now(&self) -> u64;
    fn sleep(&self, d: Duration);
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d)
    }
}

pub struct Client<C: Clock = SystemClock> {
    agent: Agent,
    base: String,
    key: Zeroizing<String>,
    pub token: Option<Token>,
    clock: C,
}

impl Client<SystemClock> {
    pub fn new(key: Zeroizing<String>, token: Option<Token>) -> Self {
        Self::build(GARMIN.into(), key, token, SystemClock, true)
    }
}

/// Where each kind is found. The addresses are those of Garmin's own client,
/// `garmin-connect-personal-api-python` 1.1.0.
fn path(want: &Want, page: usize) -> String {
    let (from, to) = (&want.from, &want.to);
    match want.kind {
        Kind::Daily => {
            format!("/usersummary-service/v2/dailysummaries?startDate={from}&endDate={to}")
        }
        Kind::Sleep => {
            format!("/sleep-service/sleep/dailySleepSummariesByDate?startDate={from}&endDate={to}")
        }
        Kind::Hrv => format!("/hrv-service/hrv/daily/{from}/{to}"),
        Kind::Weight => format!("/weight-service/weight/range/{from}/{to}?includeAll=true"),
        Kind::Vo2max => format!("/metrics-service/metrics/maxmet/daily/{from}/{to}"),
        Kind::Exercise => format!(
            "/activitylist-service/activities/search/activities?start={}&limit={SESSIONS}&startDate={from}&endDate={to}",
            page * SESSIONS
        ),
    }
}

impl<C: Clock> Client<C> {
    /// A client for a made-up server on this machine. It can reach nothing else.
    pub fn for_loopback(port: u16, key: &str, token: Option<Token>, clock: C) -> Self {
        let key = Zeroizing::new(key.into());
        Self::build(format!("http://127.0.0.1:{port}"), key, token, clock, false)
    }

    fn build(
        base: String,
        key: Zeroizing<String>,
        token: Option<Token>,
        clock: C,
        https_only: bool,
    ) -> Self {
        let agent = Agent::config_builder()
            .https_only(https_only)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .proxy(None)
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent("Salus")
            .build()
            .into();
        Client {
            agent,
            base,
            key,
            token,
            clock,
        }
    }

    pub fn now(&self) -> u64 {
        self.clock.now()
    }

    pub fn fetch(&mut self, want: &Want) -> Result<Part, Trouble> {
        if want.kind != Kind::Exercise {
            return self.get(&path(want, 0));
        }
        // All pages together become one list of lists.
        let mut pages = Vec::new();
        loop {
            let page = match self.get(&path(want, pages.len()))? {
                Part::Body(page) => page,
                Part::Refused => return Ok(Part::Refused),
            };
            let sessions = if page.is_empty() {
                0
            } else {
                let list: Vec<serde_json::Value> =
                    serde_json::from_str(&page).map_err(|_| Trouble::OddAnswer)?;
                list.len()
            };
            if sessions > 0 {
                pages.push(page);
            }
            if sessions < SESSIONS || pages.len() == 20 {
                return Ok(Part::Body(format!("[{}]", pages.join(","))));
            }
        }
    }

    /// Reads one address and returns the text exactly as received.
    fn get(&mut self, path: &str) -> Result<Part, Trouble> {
        let mut renewed = false;
        loop {
            let auth = self.bearer()?;
            self.clock.sleep(PAUSE);
            let mut response = self.with_retries(|c| {
                c.agent
                    .get(format!("{}{path}", c.base))
                    .header("Authorization", auth.as_str())
                    .header("Accept", "application/json")
                    .call()
            })?;
            match response.status().as_u16() {
                200 => return read(&mut response).map(Part::Body),
                204 => return Ok(Part::Body(String::new())),
                401 if !renewed => {
                    renewed = true;
                    self.token = None;
                }
                401 => return Err(Trouble::KeyRejected),
                400..=499 => return Ok(Part::Refused),
                _ => return Err(Trouble::OddAnswer),
            }
        }
    }

    fn bearer(&mut self) -> Result<Zeroizing<String>, Trouble> {
        let now = self.clock.now();
        if let Some(t) = &self.token {
            if now + RENEW_BEFORE < t.ends {
                return Ok(Zeroizing::new(format!("Bearer {}", t.value)));
            }
        }
        let auth = Zeroizing::new(format!("ApiKey {}", self.key.as_str()));
        let mut response = self.with_retries(|c| {
            c.agent
                .post(format!("{}{TOKEN_PATH}", c.base))
                .header("Authorization", auth.as_str())
                // The token is plain text. Asking for JSON gets status 406.
                .header("Accept", "*/*")
                .send_empty()
        })?;
        match response.status().as_u16() {
            200 => {}
            // 404 for a key that was deleted.
            400..=499 => return Err(Trouble::KeyRejected),
            _ => return Err(Trouble::OddAnswer),
        }
        let body = Zeroizing::new(read(&mut response)?);
        let value = body.trim();
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Trouble::OddAnswer);
        }
        self.token = Some(Token {
            value: value.into(),
            ends: now + TOKEN_LASTS,
        });
        Ok(Zeroizing::new(format!("Bearer {value}")))
    }

    fn with_retries(
        &self,
        send: impl Fn(&Self) -> Result<Response<Body>, ureq::Error>,
    ) -> Result<Response<Body>, Trouble> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let (trouble, asked) = match send(self) {
                Ok(r) if r.status().as_u16() == 429 => (Trouble::Paused, retry_after(&r)),
                Ok(r) if r.status().is_server_error() => (Trouble::OddAnswer, retry_after(&r)),
                Ok(r) => return Ok(r),
                Err(_) => (Trouble::Offline, Duration::ZERO),
            };
            if asked > LONGEST_WAIT {
                return Err(Trouble::Paused);
            }
            if attempt == ATTEMPTS {
                return Err(trouble);
            }
            self.clock
                .sleep(asked.max(Duration::from_secs(1 << attempt)));
        }
    }
}

fn retry_after(r: &Response<Body>) -> Duration {
    r.headers()
        .get("Retry-After")
        .and_then(|v| v.to_str().ok()?.trim().parse().ok())
        .map_or(Duration::ZERO, Duration::from_secs)
}

fn read(r: &mut Response<Body>) -> Result<String, Trouble> {
    let bytes = r
        .body_mut()
        .with_config()
        .limit(LARGEST)
        .read_to_vec()
        .map_err(|_| Trouble::OddAnswer)?;
    String::from_utf8(bytes).map_err(|_| Trouble::OddAnswer)
}
