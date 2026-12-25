//! The Garmin connector. It gets an order, asks Garmin, and reports. It never
//! sees the archive, keeps nothing, and says why it stopped only with a code.

mod client;

pub use client::{Client, Clock, SystemClock};
use salus_link::{Order, Report, Trouble, MOST_WANTS};

/// No new request after this many seconds. The rest waits for the next order.
const LONGEST: u64 = 150;

/// Does what the order says. `connect` makes the client, so that tests can use a
/// made-up server.
pub fn carry_out<C: Clock>(order: Order, connect: impl FnOnce(&Order) -> Client<C>) -> Report {
    if order.wants.len() > MOST_WANTS || !order.wants.iter().all(|w| w.is_plain()) {
        return Report {
            token: order.token,
            parts: vec![],
            stopped: Some(Trouble::Denied),
        };
    }
    let mut client = connect(&order);
    let began = client.now();
    let (mut parts, mut stopped) = (Vec::new(), None);
    for want in &order.wants {
        if client.now().saturating_sub(began) > LONGEST {
            break;
        }
        match client.fetch(want) {
            Ok(part) => parts.push(part),
            Err(trouble) => {
                stopped = Some(trouble);
                break;
            }
        }
    }
    Report {
        token: client.token,
        parts,
        stopped,
    }
}
