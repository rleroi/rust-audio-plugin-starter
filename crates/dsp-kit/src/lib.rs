//! # dsp-kit
//!
//! Building blocks for audio DSP in plain Rust.
//!
//! This crate knows nothing about plugins, hosts or GUIs, and that is on purpose:
//!
//! - **Testable.** Everything here runs in a normal `cargo test`, no DAW needed.
//! - **Portable.** If the plugin framework ever has to be replaced, none of this changes.
//! - **Safe on the audio thread.** Nothing in here allocates, locks or blocks once
//!   `prepare` has run. Functions that *do* allocate say so in their docs.
//!
//! Start with [`Processor`]: it is the one trait your own DSP implements.
//!
//! ## The rules of the audio thread
//!
//! The host calls `process` hundreds of times per second and needs the answer within a
//! millisecond or two. Anything that can take an unpredictable amount of time causes clicks:
//!
//! - no memory allocation (`Vec::push` past capacity, `Box::new`, `String`, `format!`),
//! - no locks (`Mutex`), no file or network access, no printing,
//! - no panics (a panic takes the whole DAW down).
//!
//! So: allocate everything in `prepare`, and only read and write numbers in `process`.

pub mod adsr;
pub mod bypass;
pub mod delay_line;
pub mod dynamics;
pub mod envelope;
pub mod events;
pub mod filters;
pub mod handoff;
pub mod keys;
pub mod lfo;
pub mod math;
pub mod meter;
pub mod mix;
pub mod osc;
pub mod oversample;
pub mod process;
pub mod rng;
pub mod sample;
pub mod scope;
pub mod shapers;
pub mod signals;
pub mod smooth;
#[cfg(feature = "fft")]
pub mod spectrum;
pub mod tempo;
pub mod transport;
pub mod voice;

pub use bypass::SoftBypass;
pub use delay_line::DelayLine;
pub use events::{Event, EventBuffer, EventKind, Note};
pub use lfo::Lfo;
pub use meter::{Meter, Readout};
pub use process::{AuxInput, ProcessContext, ProcessSpec, Processor, Tail, num_frames};
pub use rng::Rng;
pub use scope::Scope;
pub use smooth::Smoother;
pub use tempo::NoteValue;
pub use transport::Transport;
