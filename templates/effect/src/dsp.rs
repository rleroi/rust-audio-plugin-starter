//! The sound of the plugin. This is the file to start in.
//!
//! Plain Rust: it knows nothing about plugins, hosts or windows, which is what makes it
//! easy to test (`tests/dsp.rs` runs it without a DAW).
//!
//! As it comes, this effect only changes the level. Three places to make it your own:
//!
//! 1. `Settings`: the values your DSP works with.
//! 2. The struct below: what your DSP has to remember from one sample to the next.
//! 3. `process`: the sound itself.
//!
//! `dsp-kit` has the usual building blocks (filters, delay lines, LFOs, envelopes,
//! oversampling), and the plugins in `examples/` show them at work.

use dsp_kit::{ProcessContext, ProcessSpec, Processor, Smoother, num_frames};

/// The parameter values for one block of audio, in the units the DSP works with.
///
/// `params.rs` builds one of these from the host's parameters before every block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The factor every sample is multiplied by.
    pub gain: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

#[derive(Debug)]
pub struct TemplateEffect {
    /// Glides to a new value over a few milliseconds: a jump would be heard as a click.
    /// Give every setting that changes the sound one of these.
    gain: Smoother,
}

impl Default for TemplateEffect {
    fn default() -> Self {
        Self { gain: Smoother::linear(20.0) }
    }
}

impl Processor for TemplateEffect {
    type Settings = Settings;

    /// The sample rate is known: get ready. This is the place to allocate memory.
    fn prepare(&mut self, spec: ProcessSpec) {
        self.gain.prepare(spec.sample_rate);
    }

    /// Playback starts over: forget the past (delay lines, filter memory, envelopes).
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
            let gain = self.gain.next();
            for channel in audio.iter_mut() {
                channel[frame] *= gain;
            }
        }
    }

    // Does your effect delay the signal (lookahead, oversampling)? Add `latency_samples`.
    // Does it ring on after the input stops (delay, reverb)? Add `tail`.
    // Both are explained in `dsp_kit::Processor`.
}
