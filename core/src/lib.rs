//! C64 emulation core: no Xous dependencies, host-tested.
//!
//! * [`cpu`]: 6502 with the undocumented opcodes and NMOS decimal mode
//! * [`vic`], [`cia`], [`sid`], [`memory`]: the chips and the bus
//! * [`tones`]: sixteen colours into one bit; [`paint`]: pictures into rectangles
//! * [`keyboard`], [`joystick`]: a C64's inputs from a keyboard without releases
//! * [`machine`]: frame loop, boot, PRG launch, saved states
//! * [`disk`], [`prg`]: .d64 and .t64 images, .prg parsing and the TCP import format
//! * [`maker`]: the screen for tunes
//! * [`calm`]: holds back pictures that would flash
//! * [`files`]: files opened by programs, read and written byte by byte
//! * [`xfer`], [`room`]: receiving a file from the network, and how much may be stored
//! * [`vault`]: saves that survive being interrupted
//! * [`sound`]: what comes out of the sound chip
//! * [`basic`]: a BASIC of our own
//! * [`pace`]: how much C64 time is due
//! * [`programs`]: the built-in programs
//! * [`inside`]: what is inside the machine, as text
//! * [`rom_stub`], [`kernal`]: original stand-ins for the font and the KERNAL
//!   (no Commodore ROMs inside)

pub mod art;
pub mod basic;
pub mod calm;
pub mod cia;
pub mod cpu;
pub mod disk;
pub mod easel;
pub mod files;
pub mod inside;
pub mod joystick;
pub mod kernal;
pub mod keyboard;
pub mod lz;
pub mod machine;
pub mod maker;
pub mod memory;
pub mod pace;
pub mod pages;
pub mod paint;
pub mod past;
pub mod prg;
pub mod programs;
pub mod rom_stub;
pub mod room;
pub mod sid;
pub mod sound;
pub mod state;
pub mod tape;
pub mod tones;
pub mod vault;
pub mod vic;
pub mod watch;
pub mod xfer;

pub use machine::{Machine, RomSet};
