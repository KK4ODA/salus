use crate::{Answer, Ask, Host, Reply, Trouble};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
};

/// A page picture or a whole document has to fit.
const LARGEST: u32 = 300 << 20;

/// What the helper says without being asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// Windows was locked, or the PC is going to sleep.
    Lock,
}

#[derive(Serialize, Deserialize)]
struct Question {
    id: u64,
    ask: Ask,
}

#[derive(Serialize, Deserialize)]
enum Said {
    Event(Event),
    Answer {
        id: u64,
        result: Result<Answer, Trouble>,
    },
}

fn send(to: &Mutex<impl Write>, head: &impl Serialize, attachment: &[u8]) -> io::Result<()> {
    let head = serde_json::to_vec(head)?;
    let mut to = to.lock().unwrap_or_else(|e| e.into_inner());
    to.write_all(&(head.len() as u32).to_le_bytes())?;
    to.write_all(&(attachment.len() as u32).to_le_bytes())?;
    to.write_all(&head)?;
    to.write_all(attachment)?;
    to.flush()
}

fn receive<T: DeserializeOwned>(from: &mut impl Read) -> io::Result<(T, Vec<u8>)> {
    let mut size = [0; 8];
    from.read_exact(&mut size)?;
    let part = |i: usize| u32::from_le_bytes(size[i..i + 4].try_into().expect("four bytes"));
    let (head, attachment) = (part(0), part(4));
    if head > 1 << 24 || attachment > LARGEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut read = |n: u32| {
        let mut bytes = Vec::new();
        let got = from.take(n as u64).read_to_end(&mut bytes)?;
        if got < n as usize {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        Ok(bytes)
    };
    Ok((serde_json::from_slice(&read(head)?)?, read(attachment)?))
}

type Waiting = Arc<Mutex<Option<HashMap<u64, mpsc::Sender<Reply>>>>>;

/// The window's end.
pub struct Pipe {
    to: Mutex<Box<dyn Write + Send>>,
    waiting: Waiting,
    next: AtomicU64,
}

impl Pipe {
    /// `on_event` also learns when the helper is gone, as `None`.
    pub fn new(
        mut from: impl Read + Send + 'static,
        to: impl Write + Send + 'static,
        on_event: impl Fn(Option<Event>) + Send + 'static,
    ) -> Self {
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let listeners = waiting.clone();
        std::thread::spawn(move || {
            while let Ok((said, attachment)) = receive::<Said>(&mut from) {
                match said {
                    Said::Event(e) => on_event(Some(e)),
                    Said::Answer { id, result } => {
                        let mut all = listeners.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(listener) = all.as_mut().and_then(|a| a.remove(&id)) {
                            let _ = listener.send(result.map(|a| (a, attachment)));
                        }
                    }
                }
            }
            // Dropping the senders ends every question that is still open.
            listeners.lock().unwrap_or_else(|e| e.into_inner()).take();
            on_event(None);
        });
        Pipe {
            to: Mutex::new(Box::new(to)),
            waiting,
            next: AtomicU64::new(1),
        }
    }
}

impl Host for Pipe {
    fn ask(&self, ask: Ask, attachment: &[u8]) -> Reply {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (listener, answer) = mpsc::channel();
        self.waiting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
            .ok_or(Trouble::Lost)?
            .insert(id, listener);
        send(&self.to, &Question { id, ask }, attachment)?;
        answer.recv().map_err(|_| Trouble::Lost)?
    }
}

/// The helper's end. Returns when the window is gone. Each question gets its own
/// thread, so that an open dialog does not hold up the rest.
pub fn serve(
    mut from: impl Read,
    to: impl Write + Send + 'static,
    host: Arc<dyn Host>,
    events: mpsc::Receiver<Event>,
) {
    let to = Arc::new(Mutex::new(to));
    let out = to.clone();
    std::thread::spawn(move || {
        for event in events {
            if send(&out, &Said::Event(event), &[]).is_err() {
                return;
            }
        }
    });
    while let Ok((Question { id, ask }, attachment)) = receive(&mut from) {
        let (to, host) = (to.clone(), host.clone());
        std::thread::spawn(move || {
            let (result, attachment) = match host.ask(ask, &attachment) {
                Ok((answer, attachment)) => (Ok(answer), attachment),
                Err(e) => (Err(e), Vec::new()),
            };
            let _ = send(&to, &Said::Answer { id, result }, &attachment);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Echo;
    impl Host for Echo {
        fn ask(&self, ask: Ask, attachment: &[u8]) -> Reply {
            match ask {
                Ask::PickNote => {
                    std::thread::sleep(Duration::from_millis(200));
                    Err(Trouble::Cancelled)
                }
                _ => Ok((Answer::Piece, attachment.to_vec())),
            }
        }
    }

    #[test]
    fn answers_reach_the_right_question_and_end_with_the_helper() {
        let (window_reads, helper_writes) = io::pipe().unwrap();
        let (helper_reads, window_writes) = io::pipe().unwrap();
        let (tell, events) = mpsc::channel();
        std::thread::spawn(move || serve(helper_reads, helper_writes, Arc::new(Echo), events));
        let (heard, hear) = mpsc::channel();
        let pipe = Arc::new(Pipe::new(window_reads, window_writes, move |e| {
            let _ = heard.send(e);
        }));

        let slow = pipe.clone();
        let slow = std::thread::spawn(move || slow.ask(Ask::PickNote, &[]));
        let big = vec![7; 9 << 20];
        assert_eq!(pipe.ask(Ask::Places, &big), Ok((Answer::Piece, big)));
        assert_eq!(slow.join().unwrap(), Err(Trouble::Cancelled));
        tell.send(Event::Lock).unwrap();
        assert_eq!(hear.recv().unwrap(), Some(Event::Lock));
    }

    #[test]
    fn a_lost_helper_ends_open_questions() {
        let (window_reads, helper_writes) = io::pipe().unwrap();
        let (_helper_reads, window_writes) = io::pipe().unwrap();
        let pipe = Pipe::new(window_reads, window_writes, |_| {});
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(helper_writes);
        });
        assert_eq!(pipe.ask(Ask::Places, &[]), Err(Trouble::Lost));
        assert_eq!(pipe.ask(Ask::Places, &[]), Err(Trouble::Lost));
    }
}
