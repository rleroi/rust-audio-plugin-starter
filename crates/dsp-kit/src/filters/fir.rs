//! FIR filters: the output is a weighted sum of the last so many input samples.

use std::f32::consts::PI;

/// A filter that delays all frequencies by the same time: **linear phase**.
///
/// The filters above ([`Biquad`](super::Biquad), [`Svf`](super::Svf)) answer at once, but
/// they shift frequencies near their cutoff in time against each other. Mostly that is
/// inaudible. It matters when the filtered signal is mixed with the original (parallel
/// processing, crossovers): then the shift cancels frequencies that should have stayed.
///
/// An FIR filter with symmetric weights ("taps") shifts nothing against anything. The
/// price is a delay of half its number of taps (127 samples for 255 taps), which [`latency_samples`](Self::latency_samples)
/// tells you, and the work: every output sample takes one multiplication per tap. Use it
/// with up to a few hundred taps; for long, freely shaped filters see
/// [`LinearPhaseFilter`](super::LinearPhaseFilter).
///
/// ```
/// use dsp_kit::filters::Fir;
///
/// let mut filter = Fir::new();
/// // In `prepare`: a lowpass at 1 kHz with 127 taps. This allocates.
/// filter.set_taps(&Fir::lowpass(1_000.0, 48_000.0, 127));
/// assert_eq!(filter.latency_samples(), 63);
///
/// // In `process`: a constant signal passes a lowpass unchanged, once it has filled up.
/// let mut output = 0.0;
/// for _ in 0..127 {
///     output = filter.process(1.0);
/// }
/// assert!((output - 1.0).abs() < 1e-4);
/// ```
#[derive(Debug, Clone, Default)]
pub struct Fir {
    taps: Vec<f32>,
    /// The latest input samples, twice in a row, so the newest `taps.len()` are always one
    /// unbroken stretch of memory.
    history: Vec<f32>,
    position: usize,
}

impl Fir {
    /// A filter without taps: it passes nothing until [`set_taps`](Self::set_taps).
    pub fn new() -> Self {
        Self::default()
    }

    /// The weights of a lowpass at `cutoff_hz` with `num_taps` taps (made odd, so the delay
    /// is a whole number of samples). More taps make the step from "passes" to "blocked"
    /// steeper: it is about `3.3 * sample_rate / num_taps` Hz wide. Allocates.
    ///
    /// This is a "windowed sinc": the ideal lowpass has endlessly many taps, here it is
    /// faded out towards both ends (with a Hamming window) to make it fit.
    pub fn lowpass(cutoff_hz: f32, sample_rate: f32, num_taps: usize) -> Vec<f32> {
        let num_taps = num_taps.max(1) | 1;
        let middle = (num_taps / 2) as f32;
        let cutoff = (cutoff_hz / sample_rate).clamp(0.0, 0.5);
        let mut taps: Vec<f32> = (0..num_taps)
            .map(|n| {
                let x = n as f32 - middle;
                let sinc =
                    if x == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
                let window = if num_taps == 1 {
                    1.0
                } else {
                    0.54 - 0.46 * (2.0 * PI * n as f32 / (num_taps - 1) as f32).cos()
                };
                sinc * window
            })
            .collect();
        // Exactly unchanged at 0 Hz.
        let sum: f32 = taps.iter().sum();
        if sum.abs() > f32::EPSILON {
            for tap in &mut taps {
                *tap /= sum;
            }
        }
        taps
    }

    /// The weights of a highpass at `cutoff_hz`: everything, minus what a lowpass lets
    /// through. Allocates.
    pub fn highpass(cutoff_hz: f32, sample_rate: f32, num_taps: usize) -> Vec<f32> {
        let mut taps = Self::lowpass(cutoff_hz, sample_rate, num_taps);
        let middle = taps.len() / 2;
        for tap in &mut taps {
            *tap = -*tap;
        }
        taps[middle] += 1.0;
        taps
    }

    /// Use these weights. Allocates when their number changes: call it in `prepare`.
    pub fn set_taps(&mut self, taps: &[f32]) {
        if taps.len() != self.taps.len() {
            self.history = vec![0.0; taps.len() * 2];
            self.position = 0;
        }
        self.taps.clear();
        self.taps.extend_from_slice(taps);
    }

    /// How many taps the filter has.
    pub fn len(&self) -> usize {
        self.taps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.taps.is_empty()
    }

    /// By how many samples the output is late, if the taps are symmetric (those made by
    /// [`lowpass`](Self::lowpass) and [`highpass`](Self::highpass) are).
    pub fn latency_samples(&self) -> u32 {
        (self.taps.len().saturating_sub(1) / 2) as u32
    }

    /// Forget the past.
    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.position = 0;
    }

    /// Filter one sample.
    pub fn process(&mut self, input: f32) -> f32 {
        let len = self.taps.len();
        if len == 0 {
            return 0.0;
        }
        self.position = if self.position == 0 { len - 1 } else { self.position - 1 };
        self.history[self.position] = input;
        self.history[self.position + len] = input;
        // Newest sample first, just like the taps expect it.
        let recent = &self.history[self.position..self.position + len];
        self.taps.iter().zip(recent).map(|(tap, sample)| tap * sample).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals;

    const SAMPLE_RATE: f32 = 48_000.0;

    fn level_of(filter: &mut Fir, frequency_hz: f32) -> f32 {
        filter.reset();
        let input = signals::sine(frequency_hz, 1.0, SAMPLE_RATE, 4_800);
        let output: Vec<f32> = input.iter().map(|sample| filter.process(*sample)).collect();
        output[1_000..].iter().fold(0.0, |peak: f32, sample| peak.max(sample.abs()))
    }

    #[test]
    fn a_lowpass_passes_lows_and_blocks_highs() {
        let mut filter = Fir::new();
        filter.set_taps(&Fir::lowpass(2_000.0, SAMPLE_RATE, 255));
        assert!((level_of(&mut filter, 500.0) - 1.0).abs() < 0.01);
        assert!(level_of(&mut filter, 6_000.0) < 0.01);
    }

    #[test]
    fn a_highpass_does_the_opposite() {
        let mut filter = Fir::new();
        filter.set_taps(&Fir::highpass(2_000.0, SAMPLE_RATE, 255));
        assert!(level_of(&mut filter, 500.0) < 0.01);
        assert!((level_of(&mut filter, 6_000.0) - 1.0).abs() < 0.01);
    }

    #[test]
    fn the_output_is_late_by_half_the_length_and_keeps_its_shape() {
        let mut filter = Fir::new();
        filter.set_taps(&Fir::lowpass(8_000.0, SAMPLE_RATE, 101));
        assert_eq!(filter.latency_samples(), 50);

        // A single click comes out as a symmetric bump around the latency: linear phase.
        let output: Vec<f32> =
            signals::impulse(101).iter().map(|sample| filter.process(*sample)).collect();
        let peak = (0..output.len()).max_by(|a, b| output[*a].abs().total_cmp(&output[*b].abs()));
        assert_eq!(peak, Some(50));
        for offset in 1..=50 {
            assert!((output[50 - offset] - output[50 + offset]).abs() < 1e-7);
        }
    }

    #[test]
    fn an_even_number_of_taps_is_made_odd() {
        assert_eq!(Fir::lowpass(1_000.0, SAMPLE_RATE, 64).len(), 65);
    }

    #[test]
    fn a_filter_without_taps_is_silent_and_does_not_crash() {
        let mut filter = Fir::new();
        assert_eq!(filter.process(1.0), 0.0);
        assert!(filter.is_empty());
    }
}
