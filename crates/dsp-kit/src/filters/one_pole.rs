//! The simplest filters there are: one number of memory each.

use crate::math::flush_denormal;
use std::f32::consts::TAU;

/// A gentle low-pass or high-pass filter (6 dB per octave).
///
/// It remembers one number: a running average of the input. The low-pass output is that
/// average; the high-pass output is what is left when you subtract it.
///
/// ```
/// use dsp_kit::filters::OnePole;
///
/// let mut filter = OnePole::new();
/// filter.set_cutoff(1000.0, 48_000.0);
///
/// // A sudden jump comes out as a quick glide.
/// let first = filter.lowpass(1.0);
/// let second = filter.lowpass(1.0);
/// assert!(0.0 < first && first < second && second < 1.0);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct OnePole {
    coefficient: f32,
    state: f32,
}

impl OnePole {
    /// A filter that lets everything through until [`set_cutoff`](Self::set_cutoff) is called.
    pub const fn new() -> Self {
        Self { coefficient: 1.0, state: 0.0 }
    }

    /// Set the frequency where the filter starts to work (the level there is 3 dB down).
    pub fn set_cutoff(&mut self, cutoff_hz: f32, sample_rate: f32) {
        self.coefficient = if sample_rate > 0.0 {
            let cutoff = cutoff_hz.max(0.0).min(sample_rate * 0.49);
            1.0 - (-TAU * cutoff / sample_rate).exp()
        } else {
            1.0
        };
    }

    /// Forget the past.
    pub fn reset(&mut self) {
        self.state = 0.0;
    }

    /// Start from a known value instead of from silence (avoids a glide at the start).
    pub fn reset_to(&mut self, value: f32) {
        self.state = value;
    }

    /// One sample through the low-pass: keeps what is below the cutoff.
    #[inline]
    pub fn lowpass(&mut self, input: f32) -> f32 {
        self.state = flush_denormal(self.state + self.coefficient * (input - self.state));
        self.state
    }

    /// One sample through the high-pass: keeps what is above the cutoff.
    #[inline]
    pub fn highpass(&mut self, input: f32) -> f32 {
        input - self.lowpass(input)
    }
}

impl Default for OnePole {
    fn default() -> Self {
        Self::new()
    }
}

/// Removes a constant offset ("DC") from a signal, and nothing you can hear.
///
/// Distortion that treats the upper and lower half of a wave differently shifts the whole
/// wave up or down. That offset is silent, but it eats headroom and makes later stages
/// distort unevenly. Run the signal through this afterwards.
#[derive(Debug, Clone, Copy, Default)]
pub struct DcBlocker {
    /// How much of the previous output is kept: just below 1.
    pole: f32,
    last_input: f32,
    last_output: f32,
}

impl DcBlocker {
    /// Everything below this frequency counts as offset.
    const CUTOFF_HZ: f32 = 10.0;

    pub const fn new() -> Self {
        Self { pole: 0.999, last_input: 0.0, last_output: 0.0 }
    }

    pub fn prepare(&mut self, sample_rate: f32) {
        self.pole =
            if sample_rate > 0.0 { (-TAU * Self::CUTOFF_HZ / sample_rate).exp() } else { 0.999 };
        self.reset();
    }

    pub fn reset(&mut self) {
        self.last_input = 0.0;
        self.last_output = 0.0;
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let output = flush_denormal(input - self.last_input + self.pole * self.last_output);
        self.last_input = input;
        self.last_output = output;
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals;
    use test_kit::measure::{amplitude_at, peak};

    const SAMPLE_RATE: f32 = 48_000.0;

    /// How much louder or quieter a sine comes out, in dB.
    fn change_db(frequency: f32, mut process: impl FnMut(f32) -> f32) -> f32 {
        let input = signals::sine(frequency, 0.5, SAMPLE_RATE, 48_000);
        let output: Vec<f32> = input.iter().map(|sample| process(*sample)).collect();
        let settled = 24_000..;
        let before = amplitude_at(&input[settled.clone()], frequency, SAMPLE_RATE);
        let after = amplitude_at(&output[settled], frequency, SAMPLE_RATE);
        20.0 * (after / before).log10()
    }

    #[test]
    fn the_lowpass_is_three_decibels_down_at_its_cutoff() {
        let mut filter = OnePole::new();
        filter.set_cutoff(1000.0, SAMPLE_RATE);
        let at_cutoff = change_db(1000.0, |sample| filter.lowpass(sample));
        assert!((at_cutoff + 3.0).abs() < 0.3, "{at_cutoff} dB");

        filter.reset();
        let far_below = change_db(50.0, |sample| filter.lowpass(sample));
        assert!(far_below.abs() < 0.1, "{far_below} dB");

        filter.reset();
        let far_above = change_db(16_000.0, |sample| filter.lowpass(sample));
        assert!(far_above < -18.0, "{far_above} dB");
    }

    #[test]
    fn the_highpass_keeps_what_the_lowpass_removes() {
        let mut filter = OnePole::new();
        filter.set_cutoff(1000.0, SAMPLE_RATE);
        let far_below = change_db(50.0, |sample| filter.highpass(sample));
        assert!(far_below < -20.0, "{far_below} dB");

        filter.reset();
        let far_above = change_db(16_000.0, |sample| filter.highpass(sample));
        assert!(far_above.abs() < 1.0, "{far_above} dB");
    }

    #[test]
    fn without_a_cutoff_everything_passes() {
        let mut filter = OnePole::new();
        assert_eq!(filter.lowpass(0.7), 0.7);
        assert_eq!(filter.highpass(0.7), 0.0);
    }

    #[test]
    fn the_dc_blocker_removes_an_offset_and_keeps_the_music() {
        let mut blocker = DcBlocker::new();
        blocker.prepare(SAMPLE_RATE);

        // A constant comes out as (almost) nothing after a moment.
        let offset: Vec<f32> = (0..48_000).map(|_| blocker.process(0.5)).collect();
        assert!(peak(&offset[24_000..]) < 1e-3);

        blocker.reset();
        let bass = change_db(60.0, |sample| blocker.process(sample));
        assert!(bass.abs() < 0.2, "a low bass note changed by {bass} dB");
    }
}
