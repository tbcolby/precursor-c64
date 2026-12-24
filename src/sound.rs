//! From `c64_core::sound` to the loudspeaker.
//!
//! The codec server plays blocks of 256 samples, 32 ms each, holds up to 15, and
//! calls back whenever fewer than six wait. A thread of our own keeps a few
//! ready, so that painting never makes the sound stop. Where there is no codec
//! (hosted mode) it gives up, and the machine runs on in silence.

use c64_core::sound::{Feed, Speaker};
use codec::{Codec, FrameRing, VolumeOps, FIFO_DEPTH};
use num_traits::{FromPrimitive, ToPrimitive};
use xous::Message;

#[derive(num_derive::FromPrimitive, num_derive::ToPrimitive)]
enum Op {
    /// The codec has room.
    Room = 0,
    /// There is something to play.
    Wake,
    /// The app is left: switch the codec off when it is quiet.
    Rest,
}

/// Of the codec's 16 places one always stays empty.
const PLACES: usize = 15;

/// Start the thread. What comes back tells it to play (true), or to let the
/// codec go once the last sound has faded.
pub fn start(speaker: Speaker) -> impl Fn(bool) {
    let sid = xous::create_server().expect("sound: no server");
    let cid = xous::connect(sid).expect("sound: no connection");
    // A ring of frames is 16 KB and is copied by value on its way.
    std::thread::Builder::new().stack_size(128 * 1024).spawn(move || run(sid, cid, &speaker)).expect("sound: no thread");
    move |play| {
        let op = if play { Op::Wake } else { Op::Rest };
        // If the thread is behind, it has been told already.
        xous::try_send_message(cid, Message::new_scalar(op.to_usize().unwrap(), 0, 0, 0, 0)).ok();
    }
}

fn run(sid: xous::SID, cid: xous::CID, speaker: &Speaker) {
    let (Ok(xns), Ok(tt)) = (xous_names::XousNames::new(), ticktimer_server::Ticktimer::new()) else { return };
    let Ok(mut codec) = Codec::new(&xns) else { return };
    let mut ring = FrameRing::new();
    let mut ready = Feed::default();
    let (mut hooked, mut set_up, mut running, mut rest, mut none) = (false, false, false, false, false);
    loop {
        let Ok(msg) = xous::receive_message(sid) else { continue };
        match FromPrimitive::from_usize(msg.body.id()) {
            Some(Op::Wake) => {
                rest = false;
                if running || none || speaker.synth().quiet() {
                    continue;
                }
                if !set_up {
                    hooked = hooked || codec.hook_frame_callback(Op::Room.to_u32().unwrap(), cid).is_ok();
                    set_up = hooked && codec.setup_8k_stream().is_ok();
                    tt.sleep_ms(50).ok();
                    codec.set_speaker_volume(VolumeOps::RestoreDefault, None).ok();
                    codec.set_headphone_volume(VolumeOps::RestoreDefault, None).ok();
                }
                codec.resume().ok();
                running = codec.is_running().unwrap_or(false);
                if !running {
                    log::info!("no sound here: the codec doesn't run");
                    none = true;
                    continue;
                }
                ready.begin();
                fill(&mut codec, &mut ring, speaker, &mut ready);
            }
            Some(Op::Room) if running => {
                if speaker.synth().quiet() {
                    codec.abort().ok();
                    running = false;
                    if rest {
                        codec.power_off().ok();
                        set_up = false;
                    }
                } else {
                    fill(&mut codec, &mut ring, speaker, &mut ready);
                }
            }
            Some(Op::Rest) => {
                rest = true;
                if !running && set_up {
                    codec.power_off().ok();
                    set_up = false;
                }
            }
            _ => {}
        }
    }
}

/// Hand over as many blocks as are wanted.
fn fill(codec: &mut Codec, ring: &mut FrameRing, speaker: &Speaker, ready: &mut Feed) {
    // Asked anew: calls may have piled up while we were busy.
    let Ok((free, _)) = codec.free_frames() else { return };
    let more = ready.ask(PLACES.saturating_sub(free));
    if more == 0 {
        return;
    }
    ring.reset_ptrs();
    for _ in 0..more {
        let mut samples = [0i16; FIFO_DEPTH];
        speaker.synth().render(&mut samples);
        // The same on both sides.
        ring.nq_frame(samples.map(|s| s as u16 as u32 * 0x1_0001)).ok();
    }
    codec.swap_frames(ring).ok();
    // What comes back is the microphone. Nobody looks at it, and it is written over next time.
}
