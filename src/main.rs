#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]

//! C64 emulator shell. The 6502, CIA, VIC-II, bus and PRG logic live in
//! `core/` (c64-core, host-tested); this crate registers with GAM, pumps
//! frames, draws, and talks to the PDDB and network.

mod app;
mod import;
mod sound;
mod space;

use num_traits::{FromPrimitive, ToPrimitive};
use precursor_appkit::{app as kit, keys, pump, rng, store};

/// xous-names server name. Any unique string; NOT the GAM app name.
const SERVER_NAME: &str = "_C64 Emulator_";

#[derive(Debug, num_derive::FromPrimitive, num_derive::ToPrimitive)]
pub(crate) enum AppOp {
    Redraw = 0,
    Rawkeys,
    FocusChange,
    /// Frame pump tick (blocking scalar).
    Frame,
    /// The import thread has a result, or a wrong code came.
    ImportDone,
    BasisChanged,
    Quit,
}

/// Milliseconds between looks at the clock. How many frames to run and when to
/// draw is worked out in `App::on_frame`.
const FRAME_MS: usize = 10;

/// Heap to ask for: a machine is about 110 KB, a disk image up to 197 KB, and
/// saving takes copies of parts of them. Apps get 512 KB unless they ask.
const HEAP: usize = 2 * 1024 * 1024;

/// Ask for a bigger heap. False if there isn't one.
fn raise_heap_limit() -> bool {
    use xous::{Limits, Result, SysCall};
    let set = |old| xous::rsyscall(SysCall::AdjustProcessLimit(Limits::HeapMaximum as usize, old, HEAP));
    // The first call only tells what the limit is now: it has to be named to change it.
    match set(0) {
        Ok(Result::Scalar2(1, now)) if now >= HEAP => true,
        Ok(Result::Scalar2(1, now)) => matches!(set(now), Ok(Result::Scalar2(1, new)) if new >= HEAP),
        r => {
            log::warn!("couldn't raise the heap limit: {:?}", r);
            false
        }
    }
}

fn main() -> ! {
    log_server::init_wait().unwrap();
    log::set_max_level(log::LevelFilter::Info);
    log::info!("c64 PID is {}", xous::process::id());

    let roomy = raise_heap_limit();
    let xns = xous_names::XousNames::new().unwrap();
    let sid = xns.register_name(SERVER_NAME, None).expect("can't register server");

    // GAM app name comes from apps/manifest.json key "c64".
    let reg = kit::register(
        &xns,
        sid,
        gam::APP_NAME_C64,
        gam::UxType::Framebuffer,
        kit::Opcodes {
            redraw: AppOp::Redraw.to_u32().unwrap(),
            rawkeys: Some(AppOp::Rawkeys.to_u32().unwrap()),
            focus_change: Some(AppOp::FocusChange.to_u32().unwrap()),
            got_input: None,
        },
    );

    let games = store::Store::open("c64.games");
    let roms = store::Store::open("c64.roms");
    store::watch_bases(xous::connect(sid).unwrap(), AppOp::BasisChanged.to_usize().unwrap());
    let pump = pump::Pump::spawn(xous::connect(sid).unwrap(), AppOp::Frame.to_usize().unwrap(), FRAME_MS);
    let importer = import::Importer::new(xous::connect(sid).unwrap(), AppOp::ImportDone.to_usize().unwrap())
        .with(rng::Trng::new(&xns).ok(), roomy);

    let mut app = app::App::new(reg.screen, games, roms, importer);
    app.count_with(|| space::pages_left(&["c64.games", "c64.roms"]));
    app.sound_with(sound::start(app.speaker()));
    if !roomy {
        app.short_of_memory();
    }

    loop {
        let msg = xous::receive_message(sid).unwrap();
        match FromPrimitive::from_usize(msg.body.id()) {
            Some(AppOp::Redraw) => app.draw(true),
            Some(AppOp::Rawkeys) => xous::msg_scalar_unpack!(msg, k1, k2, k3, k4, {
                for key in keys::decode_rawkeys([k1, k2, k3, k4]) {
                    match app.on_key(key) {
                        app::Action::Stay => {}
                        app::Action::Leave => kit::leave(app.screen()),
                    }
                }
                if app.wants_frames() { pump.run() } else { pump.stop() }
                app.draw(false);
            }),
            Some(AppOp::FocusChange) => xous::msg_scalar_unpack!(msg, code, _, _, _, {
                match kit::focus_state(code) {
                    gam::FocusState::Foreground => {
                        app.on_foreground();
                        if app.wants_frames() {
                            pump.run();
                        }
                    }
                    gam::FocusState::Background => {
                        pump.stop();
                        app.on_background();
                    }
                }
            }),
            Some(AppOp::Frame) => {
                app.on_frame();
                if !app.wants_frames() {
                    pump.stop();
                }
                pump::ack(&msg);
            }
            Some(AppOp::ImportDone) => {
                app.on_import_done();
                app.draw(true);
            }
            Some(AppOp::BasisChanged) => app.reload(),
            Some(AppOp::Quit) => break,
            None => log::warn!("unknown opcode {:?}", msg.body.id()),
        }
    }
    pump.quit();
    kit::shutdown(&xns, sid)
}
