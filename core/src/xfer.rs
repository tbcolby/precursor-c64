//! Taking one file from the network. The person opens the import screen, which
//! shows a six-digit one-time code. Whoever sends has to know it:
//!
//! `(echo 123456; echo game.prg; cat game.prg) | nc ADDRESS 6464`
//!
//! So nobody else on the network can put a program here. It is not encryption:
//! the code and the file cross the network in plain text.
//!
//! Everything but the threads is here, so that it is tested over real connections.

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

use crate::prg::{parse_import, Import, MAX_IMPORT, MAX_PRG};

/// Wrong codes until the import ends.
pub const MAX_ATTEMPTS: usize = 3;
/// How long the import screen listens, sending included.
pub const TIMEOUT_SECS: u64 = 120;
/// Longest first line.
const MAX_CODE_LINE: usize = 16;

/// Six digits from `random`, all equally likely. None if there is no good
/// randomness: then there is no code, and nothing listens.
pub fn one_time_code(mut random: impl FnMut() -> Option<u32>) -> Option<String> {
    const FAIR: u32 = u32::MAX - u32::MAX % 1_000_000;
    (0..64).find_map(|_| match random() {
        None => Some(None),
        Some(n) if n < FAIR => Some(Some(format!("{:06}", n % 1_000_000))),
        Some(_) => None,
    })?
}

#[derive(Debug, PartialEq, Eq)]
enum Hello {
    /// No whole first line yet.
    Incomplete,
    Wrong,
    /// The rest begins here.
    Right(usize),
}

fn hello(got: &[u8], code: &str) -> Hello {
    let Some(end) = got.iter().take(MAX_CODE_LINE + 1).position(|&b| b == b'\n') else {
        return if got.len() > MAX_CODE_LINE { Hello::Wrong } else { Hello::Incomplete };
    };
    let line = got[..end].trim_ascii();
    // Looks at every digit, so that the time tells nothing.
    let same = line.len() == code.len() && line.iter().zip(code.as_bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
    if same && !code.is_empty() { Hello::Right(end + 1) } else { Hello::Wrong }
}

/// How often a listener looks whether it should stop.
const LOOK: Duration = Duration::from_millis(200);

/// Shared between the thread that listens and the rest of the app.
#[derive(Default)]
pub struct Control {
    cancelled: AtomicBool,
    wrong: AtomicUsize,
}

impl Control {
    /// Stop listening, within a moment.
    pub fn cancel(&self) { self.cancelled.store(true, SeqCst); }

    /// How many wrong codes came.
    pub fn wrong(&self) -> usize { self.wrong.load(SeqCst) }
}

pub struct Limits {
    /// Most bytes to take, name line included.
    pub most: usize,
    /// Silence after which a sender is given up.
    pub idle: Duration,
    /// How long to listen in all.
    pub whole: Duration,
}

impl Limits {
    /// Without much memory there is only room for programs.
    pub fn new(roomy: bool) -> Self {
        Limits {
            most: if roomy { MAX_IMPORT } else { MAX_PRG + 64 },
            idle: Duration::from_secs(8),
            whole: Duration::from_secs(TIMEOUT_SECS),
        }
    }
}

struct Session<'a> {
    code: &'a str,
    control: &'a Control,
    limits: &'a Limits,
    end: Instant,
}

impl Session<'_> {
    fn stopped(&self) -> Option<String> {
        if self.control.cancelled.load(SeqCst) {
            return Some("Cancelled.".into());
        }
        (Instant::now() >= self.end).then(|| "No whole file came in time. Nothing was stored.".into())
    }
}

/// Answer, and read on for a moment: closing with unread data would throw the
/// answer away before the sender sees it.
fn answer(stream: &mut TcpStream, text: &str) {
    stream.write_all(text.as_bytes()).and_then(|_| stream.write_all(b"\n")).ok();
    stream.shutdown(Shutdown::Write).ok();
    let (start, mut sink) = (Instant::now(), [0u8; 1024]);
    while start.elapsed() < Duration::from_secs(2) && matches!(stream.read(&mut sink), Ok(1..)) {}
}

/// Wait for one file from somebody who knows the code. `on_wrong` is called when
/// a wrong code came. Returns what to store, or a sentence for the screen.
pub fn serve(
    listener: &TcpListener,
    code: &str,
    control: &Control,
    limits: &Limits,
    on_wrong: impl Fn(),
) -> Result<Import, String> {
    const LOST: &str = "The network connection was lost. Nothing was stored.";
    let session = Session { code, control, limits, end: Instant::now() + limits.whole };
    // Never wait inside `accept`: nothing could end it.
    listener.set_nonblocking(true).map_err(|_| LOST)?;
    loop {
        if let Some(why) = session.stopped() {
            return Err(why);
        }
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                std::thread::sleep(LOOK);
                continue;
            }
            Err(e) if e.kind() == ErrorKind::ConnectionAborted => continue,
            Err(_) => return Err(LOST.into()),
        };
        stream.set_nonblocking(false).ok();
        match receive(&mut stream, &session) {
            Received::Nothing => {}
            Received::WrongCode => {
                let wrong = control.wrong.fetch_add(1, SeqCst) + 1;
                if wrong >= MAX_ATTEMPTS {
                    answer(&mut stream, "Wrong code. Nothing was stored, and the Precursor has stopped listening.");
                    return Err(format!("{MAX_ATTEMPTS} wrong codes came, so the import was stopped. Nothing was stored."));
                }
                on_wrong();
                answer(
                    &mut stream,
                    "Wrong code. Nothing was stored. The first line has to be the six digits on the Precursor's screen.",
                );
            }
            Received::File(result) => {
                match &result {
                    Ok(_) => answer(&mut stream, "ok, the Precursor has it and says on its screen if it could store it"),
                    Err(why) => answer(&mut stream, why),
                }
                return result;
            }
        }
    }
}

enum Received {
    /// Connected and left, or said nothing.
    Nothing,
    WrongCode,
    File(Result<Import, String>),
}

fn receive(stream: &mut TcpStream, session: &Session) -> Received {
    let limits = session.limits;
    let poll = (limits.idle / 4).min(Duration::from_secs(2));
    stream.set_read_timeout(Some(poll)).ok();
    let (mut buf, mut chunk) = (Vec::new(), [0u8; 2048]);
    let mut known = false;
    let mut last = Instant::now();
    // Why it ended, if not in the usual way.
    let cut = loop {
        if let Some(why) = session.stopped() {
            return Received::File(Err(why));
        }
        match stream.read(&mut chunk) {
            Ok(0) => break None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                if last.elapsed() < limits.idle {
                    continue;
                }
                break Some("The sender stopped before the end. Nothing was stored. Try again.");
            }
            Err(_) => break Some("The connection broke before the end. Nothing was stored. Try again."),
        }
        if known {
            last = Instant::now();
        } else {
            match hello(&buf, session.code) {
                Hello::Incomplete => continue, // the time runs on: the code has to come quickly
                Hello::Wrong => return Received::WrongCode,
                Hello::Right(at) => {
                    known = true;
                    last = Instant::now();
                    buf.drain(..at);
                }
            }
        }
        if buf.len() > limits.most {
            return Received::File(Err(if limits.most < MAX_IMPORT {
                "There isn't enough memory free for a disk image. Nothing was stored. Restarting the Precursor may help.".into()
            } else {
                "The file is bigger than any .prg, .t64 or .d64 this app can use. Nothing was stored.".into()
            }));
        }
    };
    if !known {
        return if buf.is_empty() { Received::Nothing } else { Received::WrongCode };
    }
    let parsed = parse_import(&buf);
    Received::File(match (cut, parsed) {
        // Some versions of nc don't hang up. Files that say how long they are can do without.
        (Some(why), Ok(i)) => if knows_its_length(&i) { Ok(i) } else { Err(why.into()) },
        (Some(why), Err(_)) => Err(why.into()),
        (None, r) => r.map_err(|e| format!("{} Nothing was stored.", e.text())),
    })
}

/// Would half of it have been refused?
fn knows_its_length(i: &Import) -> bool {
    match i {
        Import::Rom { .. } => true,
        Import::Game { file, .. } => file.len() > MAX_PRG,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;
    use std::sync::Arc;

    const CODE: &str = "042137";

    /// Run `client` against a real listener.
    fn over_tcp(limits: Limits, client: impl FnOnce(SocketAddr, Arc<Control>)) -> (Result<Import, String>, usize) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let (at, control) = (listener.local_addr().unwrap(), Arc::new(Control::default()));
        let c = control.clone();
        let server = std::thread::spawn(move || serve(&listener, CODE, &c, &limits, || {}));
        client(at, control.clone());
        (server.join().unwrap(), control.wrong())
    }

    fn quick() -> Limits { Limits { idle: Duration::from_millis(300), ..Limits::new(true) } }

    /// Send as nc does, hang up, and return the answer.
    fn send(at: SocketAddr, bytes: &[u8]) -> String {
        let mut s = TcpStream::connect(at).unwrap();
        s.write_all(bytes).ok();
        s.shutdown(Shutdown::Write).ok();
        let mut a = String::new();
        s.read_to_string(&mut a).ok();
        a
    }

    fn message(code: &str, name: &str, file: &[u8]) -> Vec<u8> {
        [code.as_bytes(), b"\n", name.as_bytes(), b"\n", file].concat()
    }

    fn disk() -> Vec<u8> {
        let mut d = crate::disk::Disk::blank(b"GAMES");
        d.write(b"ONE", &[1, 8, 1, 2, 3]).unwrap();
        d.image().to_vec()
    }

    #[test]
    fn the_right_code_brings_the_file() {
        let d = disk();
        let (r, wrong) = over_tcp(quick(), |at, _| assert!(send(at, &message(CODE, "disk.d64", &d)).starts_with("ok")));
        assert_eq!(r, Ok(Import::Game { name: "disk.d64".into(), file: d }));
        assert_eq!(wrong, 0);
        // As Windows ends lines, and with spaces.
        let (r, _) = over_tcp(quick(), |at, _| drop(send(at, b" 042137 \r\na.prg\r\n\x01\x08abc")));
        assert_eq!(r, Ok(Import::Game { name: "a.prg".into(), file: b"\x01\x08abc".to_vec() }));
    }

    #[test]
    fn wrong_and_missing_codes_are_refused() {
        let d = disk();
        let (r, wrong) = over_tcp(quick(), |at, _| {
            let a = send(at, &message("042138", "disk.d64", &d));
            assert!(a.starts_with("Wrong code. Nothing was stored."), "{a}");
            // No code: the old way to send.
            let a = send(at, &message("disk.d64", "x", &d));
            assert!(a.starts_with("Wrong code."), "{a}");
            // The right one still works after two wrong ones.
            assert!(send(at, &message(CODE, "disk.d64", &d)).starts_with("ok"));
        });
        assert!(r.is_ok());
        assert_eq!(wrong, 2);
        let (r, wrong) = over_tcp(quick(), |at, _| {
            send(at, &d);
            send(at, b"\n");
            assert!(send(at, b"04213").contains("stopped listening"));
        });
        assert_eq!(r, Err("3 wrong codes came, so the import was stopped. Nothing was stored.".into()));
        assert_eq!(wrong, 3);
    }

    #[test]
    fn dropped_connections_store_nothing() {
        let d = disk();
        let half = &message(CODE, "disk.d64", &d)[..60_000];
        // Hangs up in the middle of a disk.
        let (r, _) = over_tcp(quick(), |at, _| drop(send(at, half)));
        assert!(r.unwrap_err().ends_with("Nothing was stored."));
        // Goes quiet, without hanging up.
        let prg = message(CODE, "a.prg", &[1, 8, 1, 2]);
        for m in [half, &prg] {
            let (r, _) = over_tcp(quick(), |at, _| {
                let mut s = TcpStream::connect(at).unwrap();
                s.write_all(m).unwrap();
                std::thread::sleep(Duration::from_millis(900));
            });
            assert_eq!(r, Err("The sender stopped before the end. Nothing was stored. Try again.".into()));
        }
        // Before the code, and saying nothing at all: neither is a wrong code,
        // and neither keeps others out for long.
        let (r, wrong) = over_tcp(quick(), |at, _| {
            drop(TcpStream::connect(at).unwrap());
            let silent = TcpStream::connect(at).unwrap();
            assert!(send(at, &message(CODE, "disk.d64", &d)).starts_with("ok"));
            drop(silent);
        });
        assert_eq!((r.is_ok(), wrong), (true, 0));
    }

    #[test]
    fn a_whole_disk_is_taken_from_a_sender_that_never_hangs_up() {
        let m = message(CODE, "disk.d64", &disk());
        let (r, _) = over_tcp(quick(), |at, _| {
            let mut s = TcpStream::connect(at).unwrap();
            s.write_all(&m).unwrap();
            s.read_to_string(&mut String::new()).ok();
        });
        assert!(r.is_ok());
    }

    #[test]
    fn files_that_are_too_big_or_broken_are_refused_with_a_sentence() {
        let (r, _) = over_tcp(quick(), |at, _| {
            let a = send(at, &message(CODE, "big.d64", &vec![7; 3 * MAX_IMPORT]));
            assert!(a.is_empty() || a.starts_with("The file is bigger"), "{a}");
        });
        assert_eq!(r, Err("The file is bigger than any .prg, .t64 or .d64 this app can use. Nothing was stored.".into()));
        let small = Limits { most: Limits::new(false).most, ..quick() };
        let (r, _) = over_tcp(small, |at, _| drop(send(at, &message(CODE, "a.d64", &disk()))));
        assert!(r.unwrap_err().contains("memory"));
        for m in [message(CODE, "../x", b"abc"), message(CODE, "a", b""), format!("{CODE}\n").into_bytes()] {
            let (r, _) = over_tcp(quick(), |at, _| drop(send(at, &m)));
            assert!(r.unwrap_err().ends_with("Nothing was stored."));
        }
    }

    #[test]
    fn it_can_be_cancelled_and_times_out() {
        // While nobody is there, and while somebody is slow.
        for slow in [false, true] {
            let start = Instant::now();
            let talk = |at: SocketAddr| {
                slow.then(|| {
                    let mut s = TcpStream::connect(at).unwrap();
                    s.write_all(b"0421").unwrap();
                    s
                })
            };
            let (r, _) = over_tcp(Limits { idle: Duration::from_secs(8), ..quick() }, |at, c| {
                let s = talk(at);
                std::thread::sleep(Duration::from_millis(300));
                c.cancel();
                std::thread::sleep(Duration::from_millis(2500));
                drop(s);
            });
            assert_eq!(r, Err("Cancelled.".into()));
            let whole = Duration::from_millis(500);
            let (r, _) = over_tcp(Limits { whole, idle: Duration::from_secs(8), ..quick() }, |at, _| {
                let s = talk(at);
                std::thread::sleep(Duration::from_millis(3000));
                drop(s);
            });
            assert_eq!(r, Err("No whole file came in time. Nothing was stored.".into()));
            assert!(start.elapsed() < Duration::from_secs(9));
        }
    }

    #[test]
    fn codes_are_six_digits_and_need_randomness() {
        let mut n = 1u32;
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            let c = one_time_code(|| {
                n = n.wrapping_mul(1664525).wrapping_add(1013904223);
                Some(n)
            })
            .unwrap();
            assert!(c.len() == 6 && c.bytes().all(|b| b.is_ascii_digit()));
            seen.insert(c);
        }
        assert!(seen.len() > 190);
        assert_eq!(one_time_code(|| None), None);
        assert_eq!(one_time_code(|| Some(u32::MAX)), None, "a source that is stuck");
        assert_eq!(hello(&[b'1'; 40], CODE), Hello::Wrong);
        assert_eq!(hello(b"0421", CODE), Hello::Incomplete);
    }
}
