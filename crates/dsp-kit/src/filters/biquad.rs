//! The biquad: the workhorse filter of audio.

use std::f64::consts::TAU;

/// The five numbers that make a [`Biquad`] a particular filter.
///
/// The constructors are the formulas from Robert Bristow-Johnson's "Audio EQ Cookbook", which
/// most equalizers use. `q` sets how narrow the filter is: 0.707 is the natural choice for
/// low-pass and high-pass filters (no bump at the cutoff); for a bell, 1 is about an octave
/// and a half wide and higher values are narrower.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coefficients {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

/// The "no bump" width for low-pass and high-pass filters.
pub const BUTTERWORTH_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

impl Coefficients {
    /// A filter that changes nothing.
    pub const IDENTITY: Self = Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 };

    /// Keeps what is below `frequency_hz`.
    pub fn lowpass(frequency_hz: f32, q: f32, sample_rate: f32) -> Self {
        let Design { cos, alpha, .. } = Design::new(frequency_hz, q, 0.0, sample_rate);
        Self::normalized(
            [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        )
    }

    /// Keeps what is above `frequency_hz`.
    pub fn highpass(frequency_hz: f32, q: f32, sample_rate: f32) -> Self {
        let Design { cos, alpha, .. } = Design::new(frequency_hz, q, 0.0, sample_rate);
        Self::normalized(
            [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        )
    }

    /// Keeps a band around `frequency_hz`, at its original level.
    pub fn bandpass(frequency_hz: f32, q: f32, sample_rate: f32) -> Self {
        let Design { cos, alpha, .. } = Design::new(frequency_hz, q, 0.0, sample_rate);
        Self::normalized([alpha, 0.0, -alpha], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// Removes a narrow band around `frequency_hz`.
    pub fn notch(frequency_hz: f32, q: f32, sample_rate: f32) -> Self {
        let Design { cos, alpha, .. } = Design::new(frequency_hz, q, 0.0, sample_rate);
        Self::normalized([1.0, -2.0 * cos, 1.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// A bell: makes a band around `frequency_hz` louder or quieter by `gain_db`.
    pub fn peak(frequency_hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Self {
        let Design { cos, alpha, a } = Design::new(frequency_hz, q, gain_db, sample_rate);
        Self::normalized(
            [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
            [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
        )
    }

    /// Makes everything below `frequency_hz` louder or quieter by `gain_db`.
    pub fn low_shelf(frequency_hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Self {
        let Design { cos, alpha, a } = Design::new(frequency_hz, q, gain_db, sample_rate);
        let slope = 2.0 * a.sqrt() * alpha;
        Self::normalized(
            [
                a * ((a + 1.0) - (a - 1.0) * cos + slope),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - slope),
            ],
            [
                (a + 1.0) + (a - 1.0) * cos + slope,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - slope,
            ],
        )
    }

    /// Makes everything above `frequency_hz` louder or quieter by `gain_db`.
    pub fn high_shelf(frequency_hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Self {
        let Design { cos, alpha, a } = Design::new(frequency_hz, q, gain_db, sample_rate);
        let slope = 2.0 * a.sqrt() * alpha;
        Self::normalized(
            [
                a * ((a + 1.0) + (a - 1.0) * cos + slope),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - slope),
            ],
            [
                (a + 1.0) - (a - 1.0) * cos + slope,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - slope,
            ],
        )
    }

    /// How much louder or quieter a tone of `frequency_hz` comes out of this filter, in dB.
    ///
    /// This is plain math on the five numbers: no audio is involved, so an editor can call it
    /// a few hundred times per frame to draw the filter's curve.
    pub fn gain_db_at(&self, frequency_hz: f32, sample_rate: f32) -> f32 {
        let omega = TAU * f64::from(frequency_hz) / f64::from(sample_rate.max(1.0));
        let (cos1, cos2) = (omega.cos(), (2.0 * omega).cos());
        let power = |c0: f64, c1: f64, c2: f64| {
            c0 * c0 + c1 * c1 + c2 * c2 + 2.0 * (c0 * c1 + c1 * c2) * cos1 + 2.0 * c0 * c2 * cos2
        };
        let numerator = power(self.b0, self.b1, self.b2);
        let denominator = power(1.0, self.a1, self.a2);
        (10.0 * (numerator / denominator.max(1.0e-300)).max(1.0e-30).log10()) as f32
    }

    fn normalized(b: [f64; 3], a: [f64; 3]) -> Self {
        Self { b0: b[0] / a[0], b1: b[1] / a[0], b2: b[2] / a[0], a1: a[1] / a[0], a2: a[2] / a[0] }
    }
}

impl Default for Coefficients {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// The intermediate values all cookbook formulas share.
struct Design {
    cos: f64,
    alpha: f64,
    /// The square root of the linear gain (`1.0` for filters without a gain).
    a: f64,
}

impl Design {
    fn new(frequency_hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Self {
        let sample_rate = f64::from(sample_rate.max(1.0));
        // Keep the frequency where the formulas are stable: above zero, below half the
        // sample rate.
        let frequency = f64::from(frequency_hz).max(1.0).min(sample_rate * 0.49);
        let omega = TAU * frequency / sample_rate;
        Self {
            cos: omega.cos(),
            alpha: omega.sin() / (2.0 * f64::from(q.max(0.05))),
            a: 10.0_f64.powf(f64::from(gain_db) / 40.0),
        }
    }
}

/// A second-order filter: two samples of memory, five numbers that say what it does.
///
/// One biquad is one band of an equalizer. Put several in a row for a multi-band EQ or for
/// steeper slopes.
///
/// ```
/// use dsp_kit::filters::{Biquad, Coefficients};
///
/// let mut bell = Biquad::new();
/// // Lift 1 kHz by 6 dB (in `process`, do this only when a parameter has changed).
/// bell.set(Coefficients::peak(1000.0, 1.0, 6.0, 48_000.0));
///
/// let output = bell.process(0.5); // once per sample
/// # assert!(output.is_finite());
/// ```
///
/// Use one `Biquad` per channel: the memory belongs to one stream of samples.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    coefficients: Coefficients,
    // Calculated in 64 bits: low frequencies at high sample rates need the precision.
    s1: f64,
    s2: f64,
}

impl Biquad {
    /// A filter that changes nothing until [`set`](Self::set) is called.
    pub const fn new() -> Self {
        Self { coefficients: Coefficients::IDENTITY, s1: 0.0, s2: 0.0 }
    }

    /// Make this the filter described by `coefficients`. The memory is kept, so the sound
    /// continues without a click.
    pub fn set(&mut self, coefficients: Coefficients) {
        self.coefficients = coefficients;
    }

    pub fn coefficients(&self) -> &Coefficients {
        &self.coefficients
    }

    /// Forget the past.
    pub fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }

    /// One sample in, one sample out.
    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let Coefficients { b0, b1, b2, a1, a2 } = self.coefficients;
        let input = f64::from(input);
        // "Transposed direct form II": the arrangement that behaves best when the
        // coefficients change while audio is running.
        let output = b0 * input + self.s1;
        self.s1 = b1 * input - a1 * output + self.s2;
        self.s2 = b2 * input - a2 * output;

        // Memory that has decayed to almost nothing, or was poisoned by a broken input
        // (infinity, not-a-number), starts over from zero.
        if !(self.s1.abs() > 1.0e-30 && self.s1.is_finite()) {
            self.s1 = 0.0;
        }
        if !(self.s2.abs() > 1.0e-30 && self.s2.is_finite()) {
            self.s2 = 0.0;
        }
        output as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals;
    use test_kit::measure::amplitude_at;

    const SAMPLE_RATE: f32 = 48_000.0;

    /// How much louder or quieter a sine comes out of the filter, in dB, by listening.
    fn measured_db(coefficients: Coefficients, frequency: f32) -> f32 {
        let mut filter = Biquad::new();
        filter.set(coefficients);
        let input = signals::sine(frequency, 0.25, SAMPLE_RATE, 48_000);
        let output: Vec<f32> = input.iter().map(|sample| filter.process(*sample)).collect();
        let settled = 24_000..;
        let before = amplitude_at(&input[settled.clone()], frequency, SAMPLE_RATE);
        let after = amplitude_at(&output[settled], frequency, SAMPLE_RATE);
        20.0 * (after / before).log10()
    }

    #[test]
    fn the_formula_for_the_curve_matches_what_the_filter_does() {
        let filters = [
            Coefficients::lowpass(800.0, BUTTERWORTH_Q, SAMPLE_RATE),
            Coefficients::highpass(800.0, 2.0, SAMPLE_RATE),
            Coefficients::bandpass(800.0, 1.0, SAMPLE_RATE),
            Coefficients::peak(800.0, 1.5, 9.0, SAMPLE_RATE),
            Coefficients::peak(800.0, 1.5, -9.0, SAMPLE_RATE),
            Coefficients::low_shelf(800.0, BUTTERWORTH_Q, 6.0, SAMPLE_RATE),
            Coefficients::high_shelf(800.0, BUTTERWORTH_Q, -6.0, SAMPLE_RATE),
        ];
        for coefficients in filters {
            for frequency in [100.0, 400.0, 800.0, 1600.0, 6400.0] {
                let computed = coefficients.gain_db_at(frequency, SAMPLE_RATE);
                let measured = measured_db(coefficients, frequency);
                assert!(
                    (computed - measured).abs() < 0.1,
                    "at {frequency} Hz: computed {computed} dB, measured {measured} dB"
                );
            }
        }
    }

    #[test]
    fn lowpass_and_highpass_are_three_decibels_down_at_the_cutoff() {
        let lowpass = Coefficients::lowpass(1000.0, BUTTERWORTH_Q, SAMPLE_RATE);
        assert!((lowpass.gain_db_at(1000.0, SAMPLE_RATE) + 3.01).abs() < 0.05);
        assert!(lowpass.gain_db_at(50.0, SAMPLE_RATE).abs() < 0.01);
        // 12 dB per octave: two octaves up is 24 dB down.
        assert!((lowpass.gain_db_at(4000.0, SAMPLE_RATE) + 24.0).abs() < 1.0);

        let highpass = Coefficients::highpass(1000.0, BUTTERWORTH_Q, SAMPLE_RATE);
        assert!((highpass.gain_db_at(1000.0, SAMPLE_RATE) + 3.01).abs() < 0.05);
        assert!((highpass.gain_db_at(250.0, SAMPLE_RATE) + 24.0).abs() < 1.0);
    }

    #[test]
    fn a_bell_reaches_its_gain_in_the_middle_and_leaves_the_rest_alone() {
        let bell = Coefficients::peak(1000.0, 2.0, 12.0, SAMPLE_RATE);
        assert!((bell.gain_db_at(1000.0, SAMPLE_RATE) - 12.0).abs() < 0.01);
        assert!(bell.gain_db_at(50.0, SAMPLE_RATE).abs() < 0.2);
        assert!(bell.gain_db_at(15_000.0, SAMPLE_RATE).abs() < 0.2);

        let nothing = Coefficients::peak(1000.0, 2.0, 0.0, SAMPLE_RATE);
        assert!(nothing.gain_db_at(1000.0, SAMPLE_RATE).abs() < 1e-4, "0 dB changes nothing");
    }

    #[test]
    fn shelves_reach_their_gain_at_their_end_of_the_spectrum() {
        let low = Coefficients::low_shelf(200.0, BUTTERWORTH_Q, 9.0, SAMPLE_RATE);
        assert!((low.gain_db_at(20.0, SAMPLE_RATE) - 9.0).abs() < 0.1);
        assert!(low.gain_db_at(5000.0, SAMPLE_RATE).abs() < 0.1);

        let high = Coefficients::high_shelf(4000.0, BUTTERWORTH_Q, -9.0, SAMPLE_RATE);
        assert!((high.gain_db_at(20_000.0, SAMPLE_RATE) + 9.0).abs() < 0.2);
        assert!(high.gain_db_at(100.0, SAMPLE_RATE).abs() < 0.1);
    }

    #[test]
    fn a_notch_removes_its_frequency() {
        let notch = Coefficients::notch(1000.0, 4.0, SAMPLE_RATE);
        assert!(notch.gain_db_at(1000.0, SAMPLE_RATE) < -60.0);
        assert!(notch.gain_db_at(100.0, SAMPLE_RATE).abs() < 0.1);
    }

    #[test]
    fn impossible_settings_are_made_possible_instead_of_exploding() {
        for coefficients in [
            Coefficients::lowpass(0.0, 0.0, SAMPLE_RATE),
            Coefficients::lowpass(1.0e9, 100.0, SAMPLE_RATE),
            Coefficients::peak(-50.0, -1.0, 60.0, 0.0),
        ] {
            let mut filter = Biquad::new();
            filter.set(coefficients);
            let noise = signals::white_noise(1, 1.0, 4800);
            assert!(noise.iter().all(|sample| filter.process(*sample).is_finite()));
        }
    }

    #[test]
    fn a_broken_sample_does_not_poison_the_filter_forever() {
        let mut filter = Biquad::new();
        filter.set(Coefficients::lowpass(1000.0, BUTTERWORTH_Q, SAMPLE_RATE));
        filter.process(f32::NAN);
        filter.process(0.0);
        assert!(filter.process(0.5).is_finite());
    }

    #[test]
    fn the_untouched_filter_changes_nothing() {
        let mut filter = Biquad::new();
        for sample in [0.3, -0.7, 0.0, 1.0] {
            assert_eq!(filter.process(sample), sample);
        }
    }
}
