//! # test-kit
//!
//! Test your DSP without opening a DAW.
//!
//! - [`TestHost`] plays the role of the host: it feeds audio and notes to a
//!   [`Processor`](dsp_kit::Processor) block by block and collects the output.
//! - [`Conformance`] runs a set of checks that every plugin should pass (same result for every
//!   block size, no allocations on the audio thread, no NaNs, honest latency, ...).
//! - [`golden`] compares a render against a saved WAV file, so you notice when the sound
//!   changes by accident.
//! - [`measure`] has the measurements you need for your own assertions.
//! - [`mod@bench`] tells you how much CPU your DSP uses.
//!
//! ```
//! use dsp_kit::{ProcessContext, ProcessSpec, Processor};
//! use test_kit::{Conformance, TestHost};
//!
//! #[derive(Default)]
//! struct Halve;
//!
//! impl Processor for Halve {
//!     type Settings = ();
//!     fn prepare(&mut self, _spec: ProcessSpec) {}
//!     fn reset(&mut self) {}
//!     fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext, _: &()) {
//!         for channel in audio.iter_mut() {
//!             for sample in channel.iter_mut() {
//!                 *sample *= 0.5;
//!             }
//!         }
//!     }
//! }
//!
//! // Render something and look at the result.
//! let input = vec![vec![1.0; 100]; 2];
//! let output = TestHost::new(48_000.0, 32).render(&mut Halve, &(), &input);
//! assert_eq!(output.audio[0][99], 0.5);
//! ```

// A test library reports failure by panicking, so these lints do not apply here.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

pub mod bench;
pub mod conformance;
pub mod golden;
pub mod host;
pub mod measure;
pub mod no_alloc;

pub use conformance::Conformance;
pub use host::{Rendered, TestHost};

/// Silence: `num_channels` channels of `num_frames` zeros. The input for instruments.
pub fn silence(num_channels: usize, num_frames: usize) -> Vec<Vec<f32>> {
    vec![vec![0.0; num_frames]; num_channels]
}

/// The same signal on every channel.
pub fn on_all_channels(signal: &[f32], num_channels: usize) -> Vec<Vec<f32>> {
    vec![signal.to_vec(); num_channels]
}
