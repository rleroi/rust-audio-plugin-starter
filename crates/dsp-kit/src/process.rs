//! The contract between a plugin and its DSP.
//!
//! Everything in this template hangs on the [`Processor`] trait. The plugin shell calls it with
//! the host's audio, the test kit calls it with test signals, the benchmark calls it in a loop.
//! Your DSP cannot tell the difference - which is exactly why it is easy to test.

use crate::events::{Event, EventBuffer};
use crate::transport::Transport;

/// What we know before audio starts. Handed to [`Processor::prepare`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcessSpec {
    /// Samples per second, for example `48_000.0`.
    pub sample_rate: f32,
    /// The longest block `process` will ever receive. Size your scratch buffers with it.
    pub max_block_size: usize,
    /// Number of audio channels (1 = mono, 2 = stereo).
    pub num_channels: usize,
}

impl ProcessSpec {
    pub const fn new(sample_rate: f32, max_block_size: usize, num_channels: usize) -> Self {
        Self { sample_rate, max_block_size, num_channels }
    }
}

impl Default for ProcessSpec {
    /// 48 kHz, blocks of up to 512 samples, stereo.
    fn default() -> Self {
        Self::new(48_000.0, 512, 2)
    }
}

/// How long a processor keeps making sound after its input went silent.
///
/// Hosts use this to decide when they may stop calling the plugin (to save CPU).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tail {
    /// Silence in, silence out - immediately. Gain, EQ, saturation, ...
    #[default]
    None,
    /// The sound rings out for this many samples. Delays, reverbs, ...
    Samples(u32),
    /// Never stop calling. Oscillators, self-oscillating feedback, ...
    Infinite,
}

/// A read-only extra audio input, such as a compressor's sidechain.
///
/// Empty when the plugin has no such input.
#[derive(Debug, Clone, Copy, Default)]
pub struct AuxInput<'a> {
    channels: &'a [&'a mut [f32]],
}

impl<'a> AuxInput<'a> {
    /// An input without any channels.
    pub const NONE: AuxInput<'static> = AuxInput { channels: &[] };

    pub fn new(channels: &'a [&'a mut [f32]]) -> Self {
        Self { channels }
    }

    pub fn is_empty(&self) -> bool {
        self.channels.is_empty()
    }

    pub fn num_channels(&self) -> usize {
        self.channels.len()
    }

    /// The samples of one channel, or `None` if that channel does not exist.
    pub fn channel(&self, index: usize) -> Option<&'a [f32]> {
        self.channels.get(index).map(|channel| &**channel)
    }

    /// The loudest absolute sample value across all channels at one frame. `0.0` when empty.
    ///
    /// This is the usual "stereo linked" detector input for dynamics processing.
    pub fn peak_at(&self, frame: usize) -> f32 {
        self.channels
            .iter()
            .filter_map(|channel| channel.get(frame))
            .fold(0.0, |peak, sample| peak.max(sample.abs()))
    }
}

/// Everything the host tells us for one block, besides the audio and the parameter values.
///
/// Simple effects can ignore it completely.
#[derive(Debug)]
pub struct ProcessContext<'a> {
    /// Tempo, play state and song position at the start of this block.
    pub transport: &'a Transport,
    /// Incoming notes and other events, sorted by [`Event::offset`].
    pub events: &'a [Event],
    /// Events this processor sends back to the host (MIDI effects, voice bookkeeping).
    pub events_out: &'a mut EventBuffer,
    /// The sidechain input, if the plugin has one.
    pub sidechain: AuxInput<'a>,
}

impl<'a> ProcessContext<'a> {
    /// A context without incoming events and without a sidechain.
    pub fn new(transport: &'a Transport, events_out: &'a mut EventBuffer) -> Self {
        Self { transport, events: &[], events_out, sidechain: AuxInput::NONE }
    }

    pub fn with_events(mut self, events: &'a [Event]) -> Self {
        self.events = events;
        self
    }

    pub fn with_sidechain(mut self, sidechain: AuxInput<'a>) -> Self {
        self.sidechain = sidechain;
        self
    }
}

/// A piece of DSP: audio in, audio out.
///
/// This is the trait your own code implements, in `src/dsp.rs` of your plugin.
///
/// ## Lifecycle
///
/// 1. [`prepare`](Self::prepare) - the sample rate is known. Allocate here.
/// 2. [`reset`](Self::reset) - forget the past (playback restarted). Do not allocate.
/// 3. [`process`](Self::process) - called for every block of audio. Do not allocate.
///
/// `prepare` can be called again later, when the host changes sample rate or block size.
///
/// ## Example
///
/// ```
/// use dsp_kit::{ProcessContext, ProcessSpec, Processor, Smoother};
///
/// /// The values of all parameters for one block, as plain numbers.
/// pub struct Settings {
///     pub gain: f32,
/// }
///
/// pub struct Gain {
///     gain: Smoother,
/// }
///
/// impl Processor for Gain {
///     type Settings = Settings;
///
///     fn prepare(&mut self, spec: ProcessSpec) {
///         self.gain.prepare(spec.sample_rate);
///     }
///
///     fn reset(&mut self) {
///         self.gain.reset();
///     }
///
///     fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext, settings: &Settings) {
///         self.gain.set_target(settings.gain);
///         for frame in 0..dsp_kit::num_frames(audio) {
///             let gain = self.gain.next();
///             for channel in audio.iter_mut() {
///                 channel[frame] *= gain;
///             }
///         }
///     }
/// }
/// ```
pub trait Processor {
    /// The parameter values for one block, as plain numbers.
    ///
    /// The plugin shell builds one from the host's parameters before every `process` call.
    /// Tests build one by hand.
    type Settings;

    /// Called before audio starts, and again whenever the sample rate, block size or channel
    /// count changes. This is the place to allocate memory.
    ///
    /// Must leave the processor in the same state as a call to [`reset`](Self::reset) would.
    fn prepare(&mut self, spec: ProcessSpec);

    /// Forget everything that happened so far: clear delay lines, filter states, envelopes.
    ///
    /// Runs on the audio thread, so it must not allocate.
    fn reset(&mut self);

    /// Process one block of audio in place.
    ///
    /// `audio` is a list of channels and each channel is a list of samples. All channels have
    /// the same length, at most [`ProcessSpec::max_block_size`]. Effects read their input from
    /// `audio` and overwrite it with their output. Instruments receive silence and add their
    /// sound.
    ///
    /// Runs on the audio thread: no allocation, no locks, no panics.
    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        ctx: &mut ProcessContext<'_>,
        settings: &Self::Settings,
    );

    /// How many samples the output lags behind the input (lookahead, linear phase filters,
    /// oversampling). The host shifts other tracks by this amount to keep everything aligned.
    ///
    /// **Keep it constant.** The value right after `prepare` should be the value for good:
    /// it must not depend on the settings. When the latency changes while the music plays,
    /// the host has to stop the audio, realign every track and start again; some hosts do
    /// that with a glitch, some not until playback restarts, and the plugin formats only
    /// allow a change at certain moments. If a setting changes how long your processing
    /// takes (a quality switch, a lookahead time), always delay by the longest time and
    /// report that: [`Oversampler`](crate::oversample::Oversampler) does it that way.
    fn latency_samples(&self) -> u32 {
        0
    }

    /// The largest value [`latency_samples`](Self::latency_samples) can return after `prepare`.
    ///
    /// Only override this if your latency changes while running.
    fn max_latency_samples(&self) -> u32 {
        self.latency_samples()
    }

    /// How long the processor keeps sounding after its input went silent.
    fn tail(&self) -> Tail {
        Tail::None
    }
}

/// The number of frames (samples per channel) in a block. `0` if there are no channels.
#[inline]
pub fn num_frames(audio: &[&mut [f32]]) -> usize {
    audio.first().map_or(0, |channel| channel.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn num_frames_handles_no_channels() {
        let none: [&mut [f32]; 0] = [];
        assert_eq!(num_frames(&none), 0);

        let (mut left, mut right) = ([0.0; 16], [0.0; 16]);
        let audio: [&mut [f32]; 2] = [&mut left, &mut right];
        assert_eq!(num_frames(&audio), 16);
    }

    #[test]
    fn aux_input_reads_channels_and_peaks() {
        let (mut left, mut right) = ([0.1, -0.5, 0.0], [0.2, 0.25, 0.0]);
        let channels: [&mut [f32]; 2] = [&mut left, &mut right];
        let aux = AuxInput::new(&channels);

        assert_eq!(aux.num_channels(), 2);
        assert_eq!(aux.channel(1), Some(&[0.2, 0.25, 0.0][..]));
        assert_eq!(aux.channel(2), None);
        assert_eq!(aux.peak_at(0), 0.2);
        assert_eq!(aux.peak_at(1), 0.5);
        assert_eq!(aux.peak_at(99), 0.0);
        assert!(AuxInput::NONE.is_empty());
        assert_eq!(AuxInput::NONE.peak_at(0), 0.0);
    }
}
