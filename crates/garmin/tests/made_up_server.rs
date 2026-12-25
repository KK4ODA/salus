//! Runs the connector against a made-up Garmin server on this machine.
//! Every value here is invented.

use salus_garmin::{carry_out, Client, Clock};
use salus_link::{Kind, Order, Part, Report, Token, Trouble, Want};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};
use tiny_http::{Header, Response, Server};

const KEY: &str = "made-up-key-7f3a";

#[derive(Default)]
struct State {
    log: Vec<String>,
    /// Answers before the normal ones: status and Retry-After.
    trouble: Vec<(u16, Option<u64>)>,
    key_deleted: bool,
    redirect_to: Option<String>,
    tokens: usize,
    sessions: usize,
}

struct Garmin {
    port: u16,
    state: Arc<Mutex<State>>,
}

impl Garmin {
    fn start() -> Self {
        let server = Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                let header = |name: &str| {
                    let mut all = request.headers().iter();
                    all.find(|h| h.field.to_string().eq_ignore_ascii_case(name))
                        .map(|h| h.value.to_string())
                        .unwrap_or_default()
                };
                let (status, body, extra) = answer(
                    &mut shared.lock().unwrap(),
                    request.url(),
                    &header("authorization"),
                    &header("accept"),
                );
                let mut response = Response::from_string(body).with_status_code(status);
                extra.into_iter().for_each(|h| response.add_header(h));
                let _ = request.respond(response);
            }
        });
        Garmin { port, state }
    }

    fn set(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state.lock().unwrap())
    }

    fn requests(&self) -> usize {
        self.state.lock().unwrap().log.len()
    }
}

fn header(name: &str, value: &str) -> Option<Header> {
    Some(Header::from_bytes(name, value).unwrap())
}

fn answer(s: &mut State, url: &str, auth: &str, accept: &str) -> (u16, String, Option<Header>) {
    s.log.push(url.into());
    let plain = |status| (status, String::new(), None);
    if url.ends_with("/personal-api-key/token") {
        if s.key_deleted || auth != format!("ApiKey {KEY}") {
            return plain(404);
        }
        if accept != "*/*" {
            return plain(406);
        }
        s.tokens += 1;
        return (200, format!("made-up-token-{}\n", s.tokens), None);
    }
    if let Some(to) = &s.redirect_to {
        return (302, String::new(), header("Location", to));
    }
    if !s.trouble.is_empty() {
        let (status, wait) = s.trouble.remove(0);
        let wait = wait.and_then(|w| header("Retry-After", &w.to_string()));
        return (status, "private text".into(), wait);
    }
    if auth != format!("Bearer made-up-token-{}", s.tokens) {
        return plain(401);
    }
    if let Some((_, start)) = url.split_once("activities?start=") {
        let start: usize = start.split('&').next().unwrap().parse().unwrap();
        let page = (start..s.sessions.min(start + 100)).map(|n| format!("{{\"activityId\":{n}}}"));
        return (
            200,
            format!("[{}]", page.collect::<Vec<_>>().join(",")),
            None,
        );
    }
    (200, format!("\"{url}\""), None)
}

/// Counts waiting instead of waiting.
#[derive(Clone, Default)]
struct FakeClock {
    now: Rc<Cell<Duration>>,
    /// Without the short pause before every request.
    waited: Rc<Cell<u64>>,
}

impl Clock for FakeClock {
    fn now(&self) -> u64 {
        self.now.get().as_secs()
    }
    fn sleep(&self, d: Duration) {
        self.now.set(self.now.get() + d);
        self.waited.set(self.waited.get() + d.as_secs());
    }
}

struct Setup {
    garmin: Garmin,
    clock: FakeClock,
    token: Option<Token>,
}

impl Setup {
    fn new() -> Self {
        Setup {
            garmin: Garmin::start(),
            clock: FakeClock::default(),
            token: None,
        }
    }

    fn ask(&mut self, wants: &[Want]) -> Report {
        let order = Order {
            key: KEY.into(),
            token: self.token.take(),
            wants: wants.to_vec(),
        };
        let (port, clock) = (self.garmin.port, self.clock.clone());
        let report = carry_out(order, |o| {
            Client::for_loopback(port, &o.key, o.token.clone(), clock)
        });
        self.token = report.token.clone();
        report
    }

    fn one(&mut self) -> Result<Vec<Part>, Trouble> {
        let report = self.ask(&[want(Kind::Hrv)]);
        report.stopped.map_or(Ok(report.parts), Err)
    }
}

fn want(kind: Kind) -> Want {
    Want {
        kind,
        from: "2026-11-01".into(),
        to: "2026-11-28".into(),
    }
}

#[test]
fn asks_the_addresses_of_garmin() {
    let mut s = Setup::new();
    let parts = s.ask(&Kind::ALL.map(want)).parts;
    let expected = [
        "/usersummary-service/v2/dailysummaries?startDate=2026-11-01&endDate=2026-11-28",
        "/sleep-service/sleep/dailySleepSummariesByDate?startDate=2026-11-01&endDate=2026-11-28",
        "/hrv-service/hrv/daily/2026-11-01/2026-11-28",
        "/weight-service/weight/range/2026-11-01/2026-11-28?includeAll=true",
        "/metrics-service/metrics/maxmet/daily/2026-11-01/2026-11-28",
    ];
    for (part, url) in parts.iter().zip(expected) {
        assert_eq!(*part, Part::Body(format!("\"{url}\"")), "word for word");
    }
    assert_eq!(parts.len(), 6);
    assert_eq!(s.garmin.state.lock().unwrap().tokens, 1);
}

#[test]
fn reads_all_pages_of_sessions() {
    let mut s = Setup::new();
    for (sessions, pages) in [(0, 0), (30, 1), (200, 2), (230, 3)] {
        s.garmin.set(|g| g.sessions = sessions);
        let parts = s.ask(&[want(Kind::Exercise)]).parts;
        let [Part::Body(text)] = &parts[..] else {
            panic!()
        };
        let all: Vec<Vec<serde_json::Value>> = serde_json::from_str(text).unwrap();
        assert_eq!((all.concat().len(), all.len()), (sessions, pages));
    }
}

#[test]
fn an_order_with_anything_but_days_goes_nowhere() {
    let mut s = Setup::new();
    let mut odd = want(Kind::Hrv);
    odd.to = "2026-11-28/../../x".into();
    assert_eq!(s.ask(&[odd]).stopped, Some(Trouble::Denied));
    assert_eq!(
        s.ask(&vec![want(Kind::Hrv); 13]).stopped,
        Some(Trouble::Denied)
    );
    assert_eq!(s.garmin.requests(), 0);
}

#[test]
fn waits_as_long_as_garmin_asks() {
    let mut s = Setup::new();
    s.garmin
        .set(|g| g.trouble = vec![(429, Some(17)), (502, None)]);
    s.one().unwrap();
    assert_eq!(s.clock.waited.get(), 17 + 4);
}

#[test]
fn gives_up_for_now_when_the_wait_is_long_or_repeated() {
    let mut s = Setup::new();
    s.garmin.set(|g| g.trouble = vec![(429, Some(3600))]);
    assert_eq!(s.one(), Err(Trouble::Paused));
    assert_eq!(s.clock.waited.get(), 0);
    s.garmin.set(|g| g.trouble = vec![(429, None); 9]);
    assert_eq!(s.one(), Err(Trouble::Paused));
    assert_eq!(
        s.garmin.state.lock().unwrap().trouble.len(),
        6,
        "three attempts"
    );
}

#[test]
fn keeps_what_it_has_when_garmin_fails_in_between() {
    let mut s = Setup::new();
    // A refused kind does not stop the others.
    s.garmin.set(|g| g.trouble = vec![(403, None)]);
    let report = s.ask(&[want(Kind::Sleep), want(Kind::Hrv)]);
    assert_eq!(report.parts[0], Part::Refused);
    assert!(matches!(report.parts[1], Part::Body(_)));
    s.garmin.set(|g| {
        g.sessions = 1;
        g.trouble = vec![(204, None), (500, None), (500, None), (500, None)];
    });
    let report = s.ask(&[want(Kind::Sleep), want(Kind::Hrv)]);
    assert_eq!(report.parts, [Part::Body(String::new())]);
    assert_eq!(report.stopped, Some(Trouble::OddAnswer));
}

#[test]
fn renews_the_token_before_it_ends_and_after_a_401() {
    let mut s = Setup::new();
    let tokens = |s: &Setup| s.garmin.state.lock().unwrap().tokens;
    s.one().unwrap();
    s.clock.sleep(Duration::from_secs(22 * 3600));
    s.one().unwrap();
    assert_eq!(tokens(&s), 1);
    s.clock.sleep(Duration::from_secs(3600 + 60));
    s.one().unwrap();
    assert_eq!(tokens(&s), 2);
    s.garmin.set(|g| g.trouble = vec![(401, None)]);
    s.one().unwrap();
    assert_eq!(tokens(&s), 3);
}

#[test]
fn a_deleted_key_is_tried_once() {
    let mut s = Setup::new();
    s.garmin.set(|g| g.key_deleted = true);
    assert_eq!(s.one(), Err(Trouble::KeyRejected));
    assert_eq!(s.garmin.requests(), 1);
}

#[test]
fn never_follows_a_redirect() {
    let elsewhere = Garmin::start();
    let mut s = Setup::new();
    let to = format!("http://127.0.0.1:{}/", elsewhere.port);
    s.garmin.set(|g| g.redirect_to = Some(to));
    assert_eq!(s.one(), Err(Trouble::OddAnswer));
    assert_eq!(elsewhere.requests(), 0);
}

#[test]
fn the_program_says_nothing_about_an_order_that_it_cannot_read() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_salus-garmin"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"key\":\"made-up-key\"")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
}
