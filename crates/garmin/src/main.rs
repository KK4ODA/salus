//! `salus-garmin`: an order as JSON on standard input, a report on standard
//! output. The order holds the key, so it never goes on the command line.

use salus_garmin::{carry_out, Client};
use salus_link::Order;
use std::{
    io::{self, Read, Write},
    process::ExitCode,
};
use zeroize::Zeroizing;

fn main() -> ExitCode {
    // A message about a failure could quote what it failed on.
    std::panic::set_hook(Box::new(|_| {}));
    let mut order = Zeroizing::new(Vec::new());
    let read = io::stdin().take(1 << 20).read_to_end(&mut order);
    let Some(order) = read
        .ok()
        .and_then(|_| serde_json::from_slice::<Order>(&order).ok())
    else {
        return ExitCode::from(2);
    };
    let report = carry_out(order, |o| {
        Client::new(Zeroizing::new(o.key.clone()), o.token.clone())
    });
    let written = serde_json::to_vec(&report)
        .map_err(io::Error::from)
        .and_then(|r| io::stdout().write_all(&r));
    if written.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(3)
    }
}
