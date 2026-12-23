//! Importing over the network: `(echo CODE; echo game.prg; cat game.prg) | nc <address> 6464`.
//!
//! Each time the import screen is opened there is a new one-time code and a
//! thread that listens until a file came, the screen is closed, three codes were
//! wrong, or two minutes passed. Nothing listens otherwise. The rules are in
//! `c64_core::xfer`, where they are tested.

use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use c64_core::prg::Import;
use c64_core::xfer::{one_time_code, serve, Control, Limits};
use precursor_appkit::rng::Trng;
use xous::{Message, CID};

pub const PORT: u16 = 6464;

pub type Outcome = Result<Import, String>;

/// One opening of the import screen.
#[derive(Default)]
struct Turn {
    code: String,
    control: Control,
    slot: Mutex<Option<Outcome>>,
}

pub struct Importer {
    cid: CID,
    opcode: usize,
    trng: Option<Trng>,
    turn: Option<Arc<Turn>>,
    roomy: bool,
}

impl Importer {
    /// `opcode` is sent to `cid` when there is news.
    pub fn new(cid: CID, opcode: usize) -> Self { Self { cid, opcode, trng: None, turn: None, roomy: true } }

    /// What codes are made from. Without it nothing can be imported.
    pub fn with(mut self, trng: Option<Trng>, roomy: bool) -> Self {
        (self.trng, self.roomy) = (trng, roomy);
        self
    }

    /// Accept one import from whoever knows the code.
    pub fn arm(&mut self) {
        self.disarm();
        let news = |cid, op| drop(xous::try_send_message(cid, Message::new_scalar(op, 0, 0, 0, 0)));
        let (cid, op, limits) = (self.cid, self.opcode, Limits::new(self.roomy));
        let code = one_time_code(|| self.trng.as_ref()?.try_u32().ok());
        let turn = Arc::new(Turn { code: code.clone().unwrap_or_default(), ..Default::default() });
        self.turn = Some(turn.clone());
        let fail = |why: &str| {
            *turn.slot.lock().unwrap() = Some(Err(why.into()));
            news(cid, op);
        };
        // No good code, no listener.
        if code.is_none() {
            return fail("The Precursor gave no random numbers for a code. Restart it and try again.");
        }
        let t = turn.clone();
        let listener = std::thread::Builder::new().name("c64-import".into()).spawn(move || {
            let result = listen(&t, &limits, || news(cid, op));
            *t.slot.lock().unwrap() = Some(result);
            // This one has to arrive.
            xous::send_message(cid, Message::new_scalar(op, 0, 0, 0, 0)).ok();
        });
        if listener.is_err() {
            return fail("There isn't enough memory to listen. Restarting the Precursor may help.");
        }
    }

    /// Stop listening.
    pub fn disarm(&mut self) {
        if let Some(t) = self.turn.take() {
            t.control.cancel();
        }
    }

    /// The code to show, and how many wrong ones came.
    pub fn waiting(&self) -> Option<(String, usize)> { self.turn.as_ref().map(|t| (t.code.clone(), t.control.wrong())) }

    pub fn take_result(&self) -> Option<Outcome> { self.turn.as_ref()?.slot.lock().unwrap().take() }
}

fn listen(turn: &Turn, limits: &Limits, on_wrong: impl Fn()) -> Outcome {
    // The last one may take a moment to let go of the port.
    let mut tries = 0;
    let listener = loop {
        match TcpListener::bind(("0.0.0.0", PORT)) {
            Ok(l) => break l,
            Err(e) if tries == 5 => {
                log::error!("import bind failed: {e}");
                return Err(format!("Couldn't listen on port {PORT}. Is the Precursor on a network?"));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(500)),
        }
        tries += 1;
    };
    serve(&listener, &turn.code, &turn.control, limits, on_wrong)
}
