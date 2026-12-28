//! Blending the processed ("wet") signal with the untouched ("dry") one.

use crate::math::equal_power_mix;
use crate::{DelayLine, ProcessSpec, Smoother};

/// How the two signals are weighed against each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MixLaw {
    /// Dry falls as fast as wet rises. Right when wet is a changed copy of dry (a saturator,
    /// a compressor, an EQ): the two add up to the same level all the way.
    #[default]
    Linear,
    /// Keeps the loudness even when wet is something else than dry (a delay, a reverb), where
    /// a linear mix sounds quieter in the middle.
    EqualPower,
}

/// A dry/wet control that does the three things a plain `dry * (1 - mix) + wet * mix` forgets:
///
/// - it keeps a copy of the dry signal, so you can process the audio in place,
/// - it glides when the amount changes, so turning the knob does not click,
/// - it delays the dry signal by the latency of your processing, so the two stay lined up.
///   (Without that, mixing them gives a hollow, "phasey" sound: a comb filter.)
///
/// ```
/// use dsp_kit::mix::{DryWet, MixLaw};
/// use dsp_kit::ProcessSpec;
///
/// let mut mix = DryWet::new(MixLaw::Linear);
/// mix.prepare(ProcessSpec::new(48_000.0, 512, 1), 0); // in `prepare`: allocates
///
/// let mut samples = [1.0, 1.0, 1.0, 1.0];
/// let mut audio: [&mut [f32]; 1] = [&mut samples];
///
/// mix.capture(&audio);               // 1. remember the dry signal
/// for sample in audio[0].iter_mut() { // 2. process in place
///     *sample *= 0.5;
/// }
/// mix.blend(&mut audio, 0.5);        // 3. half dry, half wet
/// assert_eq!(samples, [0.75, 0.75, 0.75, 0.75]);
/// ```
#[derive(Debug, Clone)]
pub struct DryWet {
    law: MixLaw,
    amount: Smoother,
    /// The dry signal of the current block: one buffer per channel.
    dry: Vec<Vec<f32>>,
    /// How many samples of the current block were captured.
    captured: usize,
    /// Delays the dry signal by the latency of the wet one.
    delays: Vec<DelayLine>,
    latency: usize,
}

impl DryWet {
    pub const fn new(law: MixLaw) -> Self {
        Self {
            law,
            amount: Smoother::linear(20.0),
            dry: Vec::new(),
            captured: 0,
            delays: Vec::new(),
            latency: 0,
        }
    }

    /// Make room for blocks of `spec.max_block_size` samples and a wet signal that is up to
    /// `max_latency` samples late. Allocates: call it from `prepare`.
    pub fn prepare(&mut self, spec: ProcessSpec, max_latency: usize) {
        self.amount.prepare(spec.sample_rate);
        self.dry.resize_with(spec.num_channels, Vec::new);
        for channel in &mut self.dry {
            channel.clear();
            channel.resize(spec.max_block_size, 0.0);
        }
        self.delays.resize_with(spec.num_channels, DelayLine::new);
        for delay in &mut self.delays {
            delay.set_max_delay(max_latency.max(1));
        }
        self.latency = self.latency.min(max_latency);
        self.captured = 0;
    }

    /// Tell the mixer how many samples late the wet signal is: the latency of whatever you
    /// do between [`capture`](Self::capture) and [`blend`](Self::blend). Does not allocate.
    pub fn set_latency(&mut self, samples: usize) {
        let longest = self.delays.first().map_or(0, DelayLine::max_delay);
        self.latency = samples.min(longest);
    }

    /// Forget the past. Does not allocate.
    pub fn reset(&mut self) {
        self.amount.reset();
        self.captured = 0;
        for delay in &mut self.delays {
            delay.clear();
        }
    }

    /// Remember the dry signal. Call this before you change `audio`.
    pub fn capture(&mut self, audio: &[&mut [f32]]) {
        let latency = self.latency;
        self.captured = 0;
        for ((input, dry), delay) in audio.iter().zip(&mut self.dry).zip(&mut self.delays) {
            self.captured = input.len().min(dry.len());
            for (input, dry) in input.iter().zip(dry.iter_mut()) {
                *dry = if latency == 0 { *input } else { delay.read(latency) };
                delay.write(*input);
            }
        }
    }

    /// Mix the dry signal back in: `amount = 0.0` gives only dry, `1.0` only what is in
    /// `audio` now. Call this once per block, after processing.
    pub fn blend(&mut self, audio: &mut [&mut [f32]], amount: f32) {
        self.amount.set_target(amount.clamp(0.0, 1.0));
        let frames = audio.first().map_or(0, |channel| channel.len()).min(self.captured);

        if !self.amount.is_smoothing() {
            // The usual case: the amount holds still, so the two gains are the same for the
            // whole block.
            let (dry_gain, wet_gain) = self.gains(self.amount.current());
            for (wet, dry) in audio.iter_mut().zip(&self.dry) {
                for (wet, dry) in wet[..frames].iter_mut().zip(dry) {
                    *wet = dry * dry_gain + *wet * wet_gain;
                }
            }
            return;
        }

        for frame in 0..frames {
            let amount = self.amount.next();
            let (dry_gain, wet_gain) = self.gains(amount);
            for (wet, dry) in audio.iter_mut().zip(&self.dry) {
                wet[frame] = dry[frame] * dry_gain + wet[frame] * wet_gain;
            }
        }
    }

    /// The gains for dry and wet at a mix amount.
    fn gains(&self, amount: f32) -> (f32, f32) {
        match self.law {
            MixLaw::Linear => (1.0 - amount, amount),
            MixLaw::EqualPower => equal_power_mix(amount),
        }
    }
}

impl Default for DryWet {
    fn default() -> Self {
        Self::new(MixLaw::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepared(law: MixLaw, max_latency: usize) -> DryWet {
        let mut mix = DryWet::new(law);
        mix.prepare(ProcessSpec::new(48_000.0, 64, 2), max_latency);
        mix
    }

    /// Runs one block through the mixer, with "processing" that replaces the audio by `wet`.
    fn run(mix: &mut DryWet, dry: &[f32], wet: f32, amount: f32) -> Vec<f32> {
        let (mut left, mut right) = (dry.to_vec(), dry.to_vec());
        let mut audio: [&mut [f32]; 2] = [&mut left, &mut right];
        mix.capture(&audio);
        for channel in audio.iter_mut() {
            channel.fill(wet);
        }
        mix.blend(&mut audio, amount);
        assert_eq!(left, right, "both channels are treated alike");
        left
    }

    #[test]
    fn the_ends_are_all_dry_and_all_wet() {
        for law in [MixLaw::Linear, MixLaw::EqualPower] {
            let dry = [0.25; 8];
            assert!(
                run(&mut prepared(law, 0), &dry, 1.0, 0.0).iter().all(|s| (s - 0.25).abs() < 1e-6)
            );
            assert!(
                run(&mut prepared(law, 0), &dry, 1.0, 1.0).iter().all(|s| (s - 1.0).abs() < 1e-6)
            );
        }
    }

    #[test]
    fn half_way_the_laws_differ() {
        let dry = [1.0; 8];
        let linear = run(&mut prepared(MixLaw::Linear, 0), &dry, 0.0, 0.5);
        assert!((linear[0] - 0.5).abs() < 1e-6);
        let equal_power = run(&mut prepared(MixLaw::EqualPower, 0), &dry, 0.0, 0.5);
        assert!((equal_power[0] - 0.5_f32.sqrt()).abs() < 1e-6, "3 dB down, not 6");
    }

    #[test]
    fn a_change_of_amount_glides() {
        let mut mix = prepared(MixLaw::Linear, 0);
        run(&mut mix, &[1.0; 64], 0.0, 1.0); // the first amount is taken at once
        let output = run(&mut mix, &[1.0; 64], 0.0, 0.0);
        let largest_step =
            output.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        assert!(largest_step < 0.01, "jumped by {largest_step}");
        assert!(output[63] > output[0], "on its way to all dry");
    }

    #[test]
    fn the_dry_signal_is_delayed_to_match_the_latency() {
        let mut mix = prepared(MixLaw::Linear, 16);
        mix.set_latency(5);
        let mut impulse = [0.0; 32];
        impulse[0] = 1.0;
        let output = run(&mut mix, &impulse, 0.0, 0.0);
        let position = output.iter().position(|sample| *sample == 1.0);
        assert_eq!(position, Some(5));
    }

    #[test]
    fn the_latency_is_limited_to_what_was_prepared() {
        let mut mix = prepared(MixLaw::Linear, 4);
        mix.set_latency(1000);
        let mut impulse = [0.0; 32];
        impulse[0] = 1.0;
        let output = run(&mut mix, &impulse, 0.0, 0.0);
        assert_eq!(output.iter().position(|sample| *sample == 1.0), Some(4));
    }

    #[test]
    fn reset_forgets_the_delayed_dry_signal() {
        let mut mix = prepared(MixLaw::Linear, 16);
        mix.set_latency(10);
        run(&mut mix, &[1.0; 32], 0.0, 0.0);
        mix.reset();
        let output = run(&mut mix, &[0.0; 32], 0.0, 0.0);
        assert!(output.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn unprepared_it_leaves_the_audio_alone() {
        let mut mix = DryWet::default();
        let mut samples = [0.5; 4];
        let mut audio: [&mut [f32]; 1] = [&mut samples];
        mix.capture(&audio);
        mix.blend(&mut audio, 0.0);
        assert_eq!(samples, [0.5; 4]);
    }
}
