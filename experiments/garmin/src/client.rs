//! The network side. It can reach one host, follows no redirects and only reads.

use std::{fmt, time::Duration};
use ureq::{http::Response, Agent, Body};
use zeroize::Zeroizing;

const GARMIN: &str = "https://personal.connectapi.garmin.com";
const TOKEN_PATH: &str = "/personalapitoken-service/personal-api/personal-api-key/token";
const TOKEN_LIFETIME: Duration = Duration::from_secs(24 * 3600);
const RENEW_BEFORE: Duration = Duration::from_secs(3600);
const MAX_ATTEMPTS: u32 = 5;
/// A longer wait than this ends the sync, which continues at the next one.
const LONGEST_WAIT: Duration = Duration::from_secs(120);
const MAX_BODY: u64 = 32 * 1024 * 1024;

/// Error texts never include the key, the token or anything Garmin returned.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("Garmin did not accept the key. It may have expired or been deleted.")]
    KeyRejected,
    #[error("Garmin refused access to this data type.")]
    Forbidden,
    #[error("Garmin asked Salus to wait {0} seconds.")]
    Paused(u64),
    #[error("Garmin answered with status {0}.")]
    Status(u16),
    #[error("Garmin tried to send Salus to another address. The request was stopped.")]
    Redirect,
    #[error("Garmin could not be reached.")]
    Unreachable,
    #[error("Garmin's answer could not be read.")]
    BadAnswer,
}

/// Time, replaceable in tests.
pub trait Clock {
    fn now(&self) -> Duration;
    fn sleep(&self, d: Duration);
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d)
    }
}

struct Token {
    value: Zeroizing<String>,
    expires: Duration,
}

pub struct Client<C: Clock = SystemClock> {
    agent: Agent,
    base: String,
    key: Zeroizing<String>,
    token: Option<Token>,
    clock: C,
}

impl<C: Clock> fmt::Debug for Client<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl Client<SystemClock> {
    pub fn new(key: Zeroizing<String>) -> Self {
        Self::build(GARMIN.into(), key, SystemClock, true)
    }
}

impl<C: Clock> Client<C> {
    /// A client for a made-up server on this machine. It can reach nothing else.
    pub fn for_loopback(port: u16, key: &str, clock: C) -> Self {
        Self::build(
            format!("http://127.0.0.1:{port}"),
            Zeroizing::new(key.into()),
            clock,
            false,
        )
    }

    fn build(base: String, key: Zeroizing<String>, clock: C, https_only: bool) -> Self {
        let agent = Agent::config_builder()
            .https_only(https_only)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .proxy(None)
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent("Salus")
            .build()
            .into();
        Client {
            agent,
            base,
            key,
            token: None,
            clock,
        }
    }

    /// Reads one address and returns the body exactly as received.
    pub fn get(&mut self, path: &str) -> Result<Vec<u8>, Error> {
        let mut renewed = false;
        loop {
            let auth = self.bearer()?;
            let mut response = self.with_retries(|c| {
                c.agent
                    .get(format!("{}{path}", c.base))
                    .header("Authorization", auth.as_str())
                    .header("Accept", "application/json")
                    .call()
            })?;
            match response.status().as_u16() {
                200 => return read(&mut response),
                204 => return Ok(Vec::new()),
                401 if !renewed => {
                    renewed = true;
                    self.token = None;
                }
                401 => return Err(Error::KeyRejected),
                403 => return Err(Error::Forbidden),
                300..=399 => return Err(Error::Redirect),
                other => return Err(Error::Status(other)),
            }
        }
    }

    fn bearer(&mut self) -> Result<Zeroizing<String>, Error> {
        let now = self.clock.now();
        if let Some(t) = &self.token {
            if now + RENEW_BEFORE < t.expires {
                return Ok(Zeroizing::new(format!("Bearer {}", t.value.as_str())));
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
            401 | 403 => return Err(Error::KeyRejected),
            300..=399 => return Err(Error::Redirect),
            other => return Err(Error::Status(other)),
        }
        let body = Zeroizing::new(read(&mut response)?);
        let value = std::str::from_utf8(&body)
            .map_err(|_| Error::BadAnswer)?
            .trim();
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::BadAnswer);
        }
        let bearer = Zeroizing::new(format!("Bearer {value}"));
        self.token = Some(Token {
            value: Zeroizing::new(value.into()),
            expires: now + TOKEN_LIFETIME,
        });
        Ok(bearer)
    }

    fn with_retries(
        &self,
        send: impl Fn(&Self) -> Result<Response<Body>, ureq::Error>,
    ) -> Result<Response<Body>, Error> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let result = send(self);
            let asked = match &result {
                Ok(r) if r.status().as_u16() == 429 || r.status().is_server_error() => {
                    retry_after(r)
                }
                Ok(_) => return result.map_err(|_| Error::Unreachable),
                Err(_) => Duration::ZERO,
            };
            if asked > LONGEST_WAIT {
                return Err(Error::Paused(asked.as_secs()));
            }
            let wait = asked.max(Duration::from_secs(1 << attempt));
            if attempt == MAX_ATTEMPTS {
                return Err(match result {
                    Ok(r) if r.status().as_u16() == 429 => Error::Paused(wait.as_secs()),
                    Ok(r) => Error::Status(r.status().as_u16()),
                    Err(_) => Error::Unreachable,
                });
            }
            self.clock.sleep(wait);
        }
    }
}

fn retry_after(r: &Response<Body>) -> Duration {
    r.headers()
        .get("Retry-After")
        .and_then(|v| v.to_str().ok()?.trim().parse().ok())
        .map_or(Duration::ZERO, Duration::from_secs)
}

fn read(r: &mut Response<Body>) -> Result<Vec<u8>, Error> {
    r.body_mut()
        .with_config()
        .limit(MAX_BODY)
        .read_to_vec()
        .map_err(|_| Error::BadAnswer)
}
