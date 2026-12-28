//! The state variable filter: the filter of choice for synthesizers.

use std::f32::consts::PI;

/// A filter that gives low-pass, band-pass and high-pass at once, and stays well-behaved
/// when its cutoff is moved fast: by an envelope, an LFO or a player's finger.
///
/// (A [`Biquad`](super::Biquad) is the better choice for equalizers: more kinds of curve.
/// This is the better choice for anything that sweeps. The design is the "TPT" filter from
/// Vadim Zavalishin's *The Art of VA Filter Design*.)
///
/// ```
/// use dsp_kit::filters::Svf;
///
/// let mut filter = Svf::new();
/// filter.set(1_000.0, 2.0, 48_000.0); // cutoff in Hz, resonance, sample rate
/// let output = filter.lowpass(0.5); // once per sample
/// # assert!(output.is_finite());
/// ```
///
/// Use one per channel or per voice: the memory belongs to one stream of samples.
#[derive(Debug, Clone, Copy)]
pub struct Svf {
    g: f32,
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    ic1: f32,
    ic2: f32,
}

/// The three outputs of an [`Svf`] for one sample.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SvfOutput {
    pub low: f32,
    pub band: f32,
    pub high: f32,
}

impl Svf {
    /// A filter that is wide open until [`set`](Self::set) is called.
    pub const fn new() -> Self {
        Self { g: 0.0, k: 1.0, a1: 1.0, a2: 0.0, a3: 0.0, ic1: 0.0, ic2: 0.0 }
    }

    /// Set the cutoff in Hz and the resonance: 0.707 is flat, higher values emphasize the
    /// cutoff more and more, up to a whistle. Cheap enough to call for every sample.
    pub fn set(&mut self, cutoff_hz: f32, resonance: f32, sample_rate: f32) {
        let sample_rate = sample_rate.max(1.0);
        let cutoff = cutoff_hz.clamp(1.0, sample_rate * 0.49);
        self.g = (PI * cutoff / sample_rate).tan();
        self.k = 1.0 / resonance.max(0.05);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
    }

    /// Forget the past.
    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }

    /// One sample in, all three outputs back.
    #[inline]
    pub fn process(&mut self, input: f32) -> SvfOutput {
        let v3 = input - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        // Memory that has faded to almost nothing, or was poisoned by a broken input, starts
        // over from zero.
        if !(self.ic1.abs() > 1.0e-20 && self.ic1.is_finite()) {
            self.ic1 = 0.0;
        }
        if !(self.ic2.abs() > 1.0e-20 && self.ic2.is_finite()) {
            self.ic2 = 0.0;
        }
        SvfOutput { low: v2, band: v1, high: input - self.k * v1 - v2 }
    }

    /// One sample in, the low-pass output back.
    #[inline]
    pub fn lowpass(&mut self, input: f32) -> f32 {
        self.process(input).low
    }

    /// One sample in, the high-pass output back.
    #[inline]
    pub fn highpass(&mut self, input: f32) -> f32 {
        self.process(input).high
    }

    /// One sample in, the band-pass output back.
    #[inline]
    pub fn bandpass(&mut self, input: f32) -> f32 {
        self.process(input).band
    }
}

impl Default for Svf {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals;
    use test_kit::measure::amplitude_at;

    const SAMPLE_RATE: f32 = 48_000.0;

    /// How much louder or quieter a sine comes out, in dB.
    fn gain_db(mut pick: impl FnMut(SvfOutput) -> f32, resonance: f32, frequency: f32) -> f32 {
        let mut filter = Svf::new();
        filter.set(1_000.0, resonance, SAMPLE_RATE);
        let input = signals::sine(frequency, 0.5, SAMPLE_RATE, 48_000);
        let output: Vec<f32> = input.iter().map(|sample| pick(filter.process(*sample))).collect();
        20.0 * (amplitude_at(&output[24_000..], frequency, SAMPLE_RATE) / 0.5).log10()
    }

    #[test]
    fn the_three_outputs_keep_their_side_of_the_cutoff() {
        let low = |frequency| gain_db(|output| output.low, 0.707, frequency);
        let high = |frequency| gain_db(|output| output.high, 0.707, frequency);
        let band = |frequency| gain_db(|output| output.band, 0.707, frequency);

        assert!(low(100.0).abs() < 0.1 && (low(1_000.0) + 3.0).abs() < 0.1);
        assert!((low(4_000.0) + 24.0).abs() < 1.5, "12 dB per octave: {}", low(4_000.0));
        assert!(high(10_000.0).abs() < 0.2 && (high(1_000.0) + 3.0).abs() < 0.1);
        assert!((high(250.0) + 24.0).abs() < 1.0, "{}", high(250.0));
        assert!(band(1_000.0) > band(250.0) + 8.0 && band(1_000.0) > band(4_000.0) + 8.0);
    }

    #[test]
    fn resonance_lifts_the_cutoff() {
        let at_cutoff = |resonance| gain_db(|output| output.low, resonance, 1_000.0);
        assert!(
            (at_cutoff(4.0) - 12.04).abs() < 0.2,
            "a resonance of 4 is +12 dB: {}",
            at_cutoff(4.0)
        );
    }

    #[test]
    fn sweeping_the_cutoff_fast_stays_stable() {
        let mut filter = Svf::new();
        let input = signals::white_noise(1, 0.5, 48_000);
        let mut loudest = 0.0_f32;
        for (index, sample) in input.iter().enumerate() {
            // From 50 Hz to 15 kHz and back, 200 times per second.
            let sweep = (index as f32 * 200.0 / SAMPLE_RATE).fract();
            filter.set(50.0 * 300.0_f32.powf((2.0 * sweep - 1.0).abs()), 8.0, SAMPLE_RATE);
            loudest = loudest.max(filter.lowpass(*sample).abs());
        }
        assert!(loudest.is_finite() && loudest < 8.0, "{loudest}");
    }

    #[test]
    fn broken_input_does_not_stick() {
        let mut filter = Svf::new();
        filter.set(1_000.0, 1.0, SAMPLE_RATE);
        filter.process(f32::NAN);
        filter.process(0.0);
        assert!(filter.lowpass(0.5).is_finite());
    }
}
