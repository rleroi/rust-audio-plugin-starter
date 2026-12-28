//! The sound of the plugin.
//!
//! This file is plain Rust: it knows nothing about plugins, hosts or windows. That is what
//! makes it easy to test (`tests/dsp.rs` runs it without a DAW) and it is the file you will
//! spend most of your time in.

use dsp_kit::{ProcessContext, ProcessSpec, Processor, Smoother, num_frames};

/// The parameter values for one block of audio, in the units the DSP works with.
///
/// `params.rs` builds one of these from the host's parameters before every block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The factor every sample is multiplied by: 1.0 leaves the signal as it is, 0.5 is
    /// about 6 dB quieter, 2.0 about 6 dB louder.
    pub gain: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

/// Makes the signal louder or quieter.
#[derive(Debug)]
pub struct Gain {
    /// Glides to a new gain over a few milliseconds. Jumping there at once would put a step
    /// into the waveform, and a step is a click.
    gain: Smoother,
}

impl Default for Gain {
    fn default() -> Self {
        Self { gain: Smoother::linear(20.0) }
    }
}

impl Processor for Gain {
    type Settings = Settings;

    /// The sample rate is known: get ready. This is the place to allocate memory.
    fn prepare(&mut self, spec: ProcessSpec) {
        self.gain.prepare(spec.sample_rate);
    }

    /// Playback starts over: forget the past.
    fn reset(&mut self) {
        self.gain.reset();
    }

    /// Process one block of audio in place. Runs on the audio thread, hundreds of times per
    /// second: no allocating, no locking, no waiting.
    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        _ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        self.gain.set_target(settings.gain);

        for frame in 0..num_frames(audio) {
            // One gain value per frame, used for all channels, so left and right stay equal.
            let gain = self.gain.next();
            for channel in audio.iter_mut() {
                channel[frame] *= gain;
            }
        }
    }
}
