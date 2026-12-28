//! Oscillators: the raw tone of a synthesizer.

/// The shape of one round of an [`Oscillator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Waveform {
    /// One pure tone, no overtones.
    Sine,
    /// Bright and buzzy: every overtone.
    #[default]
    Saw,
    /// Hollow: every other overtone.
    Square,
    /// Soft: every other overtone, but quiet ones.
    Triangle,
}

impl Waveform {
    /// The textbook shape at `phase` (0 to 1), from -1 to 1: what an editor draws. The
    /// oscillator itself rounds the corners of the saw and the square a little.
    pub fn value_at(self, phase: f32) -> f32 {
        let phase = phase.rem_euclid(1.0);
        match self {
            Waveform::Sine => (std::f32::consts::TAU * phase).sin(),
            Waveform::Saw => 2.0 * phase - 1.0,
            Waveform::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Waveform::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
        }
    }
}

/// An oscillator that stays clean up to the highest notes.
///
/// A saw or a square drawn straight from the textbook has sharp jumps, and a jump contains
/// frequencies far above what a sample rate can hold. Those fold back as harsh, out-of-tune
/// tones (aliasing). This oscillator smooths each jump over two samples, a method known as
/// polyBLEP, which removes most of that at almost no cost.
///
/// ```
/// use dsp_kit::osc::{Oscillator, Waveform};
///
/// let mut oscillator = Oscillator::new();
/// oscillator.set_waveform(Waveform::Saw);
/// oscillator.set_frequency(440.0, 48_000.0);
/// let sample = oscillator.next(); // once per sample
/// # assert!(sample.abs() <= 1.0);
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct Oscillator {
    waveform: Waveform,
    phase: f32,
    /// How far the phase moves per sample: frequency divided by sample rate.
    step: f32,
}

impl Oscillator {
    pub const fn new() -> Self {
        Self { waveform: Waveform::Saw, phase: 0.0, step: 0.0 }
    }

    pub fn set_waveform(&mut self, waveform: Waveform) {
        self.waveform = waveform;
    }

    /// Cheap enough to call for every sample, which is how pitch bends and vibrato are made.
    pub fn set_frequency(&mut self, frequency_hz: f32, sample_rate: f32) {
        // Above half the sample rate there is nothing to play.
        self.step = (frequency_hz / sample_rate.max(1.0)).clamp(0.0, 0.5);
    }

    /// Start the wave from the beginning.
    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    /// Where in the round the oscillator is, from 0 to 1.
    pub fn phase(&self) -> f32 {
        self.phase
    }

    pub fn set_phase(&mut self, phase: f32) {
        self.phase = phase.rem_euclid(1.0);
    }

    /// The next sample, from -1 to 1.
    #[inline]
    #[allow(clippy::should_implement_trait)] // not an iterator: it never ends
    pub fn next(&mut self) -> f32 {
        let (phase, step) = (self.phase, self.step);
        let value = match self.waveform {
            Waveform::Sine | Waveform::Triangle => self.waveform.value_at(phase),
            Waveform::Saw => Waveform::Saw.value_at(phase) - blep(phase, step),
            Waveform::Square => {
                // A square has two jumps per round: up at 0, down halfway.
                let halfway = (phase + 0.5).fract();
                Waveform::Square.value_at(phase) + blep(phase, step) - blep(halfway, step)
            }
        };
        self.phase += step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        value
    }
}

/// The correction that rounds off a jump of height 2 at phase 0: non-zero only within one
/// sample on either side of it.
#[inline]
fn blep(phase: f32, step: f32) -> f32 {
    if step <= 0.0 {
        0.0
    } else if phase < step {
        // Just after the jump.
        let t = phase / step;
        2.0 * t - t * t - 1.0
    } else if phase > 1.0 - step {
        // Just before it.
        let t = (phase - 1.0) / step;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_1_PI;
    use test_kit::measure::amplitude_at;

    const SAMPLE_RATE: f32 = 48_000.0;
    const WAVEFORMS: [Waveform; 4] =
        [Waveform::Sine, Waveform::Saw, Waveform::Square, Waveform::Triangle];

    fn render(waveform: Waveform, frequency_hz: f32, num_samples: usize) -> Vec<f32> {
        let mut oscillator = Oscillator::new();
        oscillator.set_waveform(waveform);
        oscillator.set_frequency(frequency_hz, SAMPLE_RATE);
        (0..num_samples).map(|_| oscillator.next()).collect()
    }

    #[test]
    fn every_waveform_plays_the_asked_pitch_within_full_scale() {
        for waveform in WAVEFORMS {
            let signal = render(waveform, 440.0, 48_000);
            assert!(signal.iter().all(|sample| sample.abs() <= 1.001), "{waveform:?}");
            let fundamental = amplitude_at(&signal, 440.0, SAMPLE_RATE);
            assert!(fundamental > 0.5, "{waveform:?}: {fundamental} at 440 Hz");
            assert!(amplitude_at(&signal, 311.0, SAMPLE_RATE) < 0.01, "{waveform:?}");
        }
    }

    #[test]
    fn a_saw_has_every_overtone_and_a_square_every_other_one() {
        let saw = render(Waveform::Saw, 200.0, 48_000);
        let square = render(Waveform::Square, 200.0, 48_000);
        // Textbook levels: 2/(pi n) for a saw, 4/(pi n) for the odd ones of a square.
        let (second_of_saw, third_of_square) = (FRAC_1_PI, 4.0 * FRAC_1_PI / 3.0);
        assert!((amplitude_at(&saw, 400.0, SAMPLE_RATE) - second_of_saw).abs() < 0.01);
        assert!((amplitude_at(&square, 600.0, SAMPLE_RATE) - third_of_square).abs() < 0.01);
        assert!(amplitude_at(&square, 400.0, SAMPLE_RATE) < 0.005);
    }

    #[test]
    fn rounding_the_jumps_keeps_high_notes_clean() {
        // A saw at 5 kHz: its overtones at 25 and 30 kHz would fold back to 23 and 18 kHz.
        let frequency = 5_000.0;
        let rounded = render(Waveform::Saw, frequency, 48_000);
        let textbook: Vec<f32> = (0..48_000)
            .map(|n| Waveform::Saw.value_at(n as f32 * frequency / SAMPLE_RATE))
            .collect();
        let folded = |signal: &[f32]| amplitude_at(signal, 18_000.0, SAMPLE_RATE);
        assert!(folded(&textbook) > 0.08, "{}", folded(&textbook));
        assert!(folded(&rounded) < folded(&textbook) / 4.0, "{}", folded(&rounded));
    }

    #[test]
    fn the_drawn_shapes_start_where_expected() {
        assert_eq!(Waveform::Sine.value_at(0.0), 0.0);
        assert_eq!(Waveform::Saw.value_at(0.5), 0.0);
        assert_eq!(Waveform::Square.value_at(0.25), 1.0);
        assert_eq!(Waveform::Triangle.value_at(0.5), 1.0);
        assert_eq!(Waveform::Triangle.value_at(0.0), -1.0);
    }

    #[test]
    fn silent_until_given_a_frequency() {
        let mut oscillator = Oscillator::new();
        oscillator.set_waveform(Waveform::Sine);
        assert_eq!(oscillator.next(), 0.0);
        assert_eq!(oscillator.phase(), 0.0);
    }
}
