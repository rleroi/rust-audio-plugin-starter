//! A low-frequency oscillator: a slow wave that moves something else.
//!
//! An LFO is not heard itself. It turns a knob for you, a few times per second: the volume
//! (tremolo), the pitch (vibrato), a filter (wah), a delay time (chorus).

use crate::rng::Rng;
use crate::tempo::NoteValue;
use std::f32::consts::TAU;

/// The form of the wave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Shape {
    /// Smooth, like a swing.
    #[default]
    Sine,
    /// Straight up, straight down.
    Triangle,
    /// Rises slowly, drops at once.
    SawUp,
    /// Drops slowly, rises at once.
    SawDown,
    /// High for half the time, low for the other half.
    Square,
    /// A new random value for every round ("sample and hold").
    Random,
}

impl Shape {
    /// The value of the wave at `phase`, how far into one round it is (`0.0..1.0`). The
    /// result is between `-1.0` and `1.0`.
    ///
    /// Useful for drawing the shape. For [`Shape::Random`] this draws a fixed pattern of
    /// steps: the real values are different every round.
    pub fn value_at(self, phase: f32) -> f32 {
        let phase = phase.rem_euclid(1.0);
        match self {
            Shape::Sine => (phase * TAU).sin(),
            // Starts at zero and rises, like the sine.
            Shape::Triangle => 1.0 - 4.0 * ((phase + 0.25).rem_euclid(1.0) - 0.5).abs(),
            Shape::SawUp => 2.0 * phase - 1.0,
            Shape::SawDown => 1.0 - 2.0 * phase,
            Shape::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Shape::Random => {
                const STEPS: [f32; 4] = [0.5, -0.35, 0.9, -0.8];
                STEPS[((phase * STEPS.len() as f32) as usize).min(STEPS.len() - 1)]
            }
        }
    }
}

/// A low-frequency oscillator.
///
/// ```
/// use dsp_kit::Lfo;
/// use dsp_kit::lfo::Shape;
///
/// let mut lfo = Lfo::new();
/// lfo.prepare(48_000.0);
/// lfo.set_shape(Shape::Triangle);
/// lfo.set_rate_hz(2.0); // two rounds per second
///
/// let first = lfo.next(); // one value per sample, between -1 and 1
/// assert_eq!(first, 0.0);
/// ```
#[derive(Debug, Clone)]
pub struct Lfo {
    shape: Shape,
    /// How far into the current round, `0.0..1.0`.
    phase: f32,
    /// How much the phase advances per sample.
    increment: f32,
    sample_rate: f32,
    rate_hz: f32,
    rng: Rng,
    /// The value of the current round of [`Shape::Random`].
    held: f32,
}

impl Lfo {
    /// How far (in rounds) the oscillator may be from the song position and still count as
    /// in step. A third of a degree: far more than rounding errors, far less than anyone
    /// can hear.
    const IN_STEP: f32 = 1.0e-3;

    pub const fn new() -> Self {
        Self {
            shape: Shape::Sine,
            phase: 0.0,
            increment: 0.0,
            sample_rate: 0.0,
            rate_hz: 1.0,
            rng: Rng::new(0x1F0_5EED),
            held: 0.0,
        }
    }

    /// Tell the oscillator the sample rate. Also starts it over.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.set_rate_hz(self.rate_hz);
        self.reset();
    }

    /// Start over at the beginning of a round.
    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.rng = Rng::new(0x1F0_5EED);
        self.held = self.rng.next_bipolar();
    }

    pub fn set_shape(&mut self, shape: Shape) {
        self.shape = shape;
    }

    /// The speed in rounds per second.
    pub fn set_rate_hz(&mut self, rate_hz: f32) {
        self.rate_hz = rate_hz.max(0.0);
        self.increment =
            if self.sample_rate > 0.0 { (self.rate_hz / self.sample_rate).min(0.5) } else { 0.0 };
    }

    /// Lock the oscillator to the song: one round per `length`, at `tempo_bpm`, positioned
    /// where the song is right now.
    ///
    /// Call this at the start of every block while the host is playing. The LFO then lines up
    /// with the bar lines wherever playback starts, instead of drifting freely.
    ///
    /// While the song simply plays on, the oscillator keeps counting by itself and this only
    /// checks that it is still in step. It jumps when the song does: at the start of
    /// playback, when the playhead is moved, at the end of a loop. (Jumping to the song
    /// position on every block would work too, but then the tiniest rounding difference
    /// between the host's clock and ours would make the result depend on the block size.)
    pub fn sync(&mut self, length: NoteValue, tempo_bpm: f64, position_beats: Option<f64>) {
        self.set_rate_hz(length.hz(tempo_bpm) as f32);
        if let Some(position) = position_beats {
            let expected = length.phase_at(position);
            // The distance around the circle: 0.99 and 0.01 are close together.
            let apart = (expected - self.phase).abs();
            if apart.min(1.0 - apart) > Self::IN_STEP {
                self.phase = expected;
            }
        }
    }

    /// Where in its round the oscillator is, `0.0..1.0`.
    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// Jump to a place in the round, `0.0..1.0`.
    pub fn set_phase(&mut self, phase: f32) {
        self.phase = phase.rem_euclid(1.0);
    }

    /// The value for the next sample, between `-1.0` and `1.0`. Call once per sample.
    #[inline]
    #[allow(clippy::should_implement_trait)] // not an iterator: it never ends
    pub fn next(&mut self) -> f32 {
        let value = self.value_at_offset(0.0);
        self.phase += self.increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.held = self.rng.next_bipolar();
        }
        value
    }

    /// The current value as it would be `offset` of a round further on, without advancing.
    /// For a second voice that runs behind or ahead of the first: the right channel of a
    /// stereo tremolo, for example.
    #[inline]
    pub fn value_at_offset(&self, offset: f32) -> f32 {
        match self.shape {
            Shape::Random => self.held,
            shape => shape.value_at(self.phase + offset),
        }
    }
}

impl Default for Lfo {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Shape; 6] =
        [Shape::Sine, Shape::Triangle, Shape::SawUp, Shape::SawDown, Shape::Square, Shape::Random];

    #[test]
    fn every_shape_stays_between_minus_one_and_one() {
        for shape in ALL {
            for step in 0..1000 {
                let value = shape.value_at(step as f32 / 1000.0);
                assert!((-1.0..=1.0).contains(&value), "{shape:?} gave {value}");
            }
        }
    }

    #[test]
    fn shapes_have_their_landmarks() {
        assert!(Shape::Sine.value_at(0.25) > 0.999);
        assert!(Shape::Sine.value_at(0.75) < -0.999);
        assert_eq!(Shape::Triangle.value_at(0.0), 0.0);
        assert_eq!(Shape::Triangle.value_at(0.25), 1.0);
        assert_eq!(Shape::Triangle.value_at(0.75), -1.0);
        assert_eq!(Shape::SawUp.value_at(0.0), -1.0);
        assert_eq!(Shape::SawDown.value_at(0.0), 1.0);
        assert_eq!(Shape::Square.value_at(0.1), 1.0);
        assert_eq!(Shape::Square.value_at(0.6), -1.0);
    }

    #[test]
    fn one_round_takes_as_long_as_the_rate_says() {
        let mut lfo = Lfo::new();
        lfo.prepare(1000.0);
        lfo.set_shape(Shape::SawUp);
        lfo.set_rate_hz(10.0); // 100 samples per round
        let values: Vec<f32> = (0..200).map(|_| lfo.next()).collect();
        assert_eq!(values[0], -1.0);
        assert!((values[50] - 0.0).abs() < 1e-3);
        assert!(values[98] > 0.95);
        // The second round starts 100 samples later (give or take one: the phase is a sum of
        // a hundred small steps, and those do not add up to exactly 1).
        let restart =
            values.iter().skip(50).position(|value| *value < -0.95).map(|index| index + 50);
        assert!(matches!(restart, Some(100 | 101)), "restarted at {restart:?}");
    }

    #[test]
    fn random_holds_one_value_per_round_and_repeats_after_reset() {
        let mut lfo = Lfo::new();
        lfo.prepare(1000.0);
        lfo.set_shape(Shape::Random);
        lfo.set_rate_hz(100.0); // 10 samples per round
        let first: Vec<f32> = (0..30).map(|_| lfo.next()).collect();
        assert!(first[..10].iter().all(|value| *value == first[0]));
        assert_ne!(first[0], first[10]);

        lfo.reset();
        let again: Vec<f32> = (0..30).map(|_| lfo.next()).collect();
        assert_eq!(first, again, "the same sequence every time: renders are repeatable");
    }

    #[test]
    fn sync_puts_the_oscillator_where_the_song_is() {
        let mut lfo = Lfo::new();
        lfo.prepare(48_000.0);
        lfo.set_shape(Shape::SawUp);
        // One round per bar, and the song is at beat 3 of 4.
        lfo.sync(NoteValue::WHOLE, 120.0, Some(3.0));
        assert_eq!(lfo.phase(), 0.75);
        assert_eq!(lfo.next(), 0.5);

        // Without a position only the speed is set.
        lfo.sync(NoteValue::QUARTER, 120.0, None);
        let before = lfo.phase();
        lfo.next();
        assert!((lfo.phase() - before - 2.0 / 48_000.0).abs() < 1e-7);
    }

    #[test]
    fn sync_leaves_an_oscillator_alone_that_is_in_step() {
        let mut lfo = Lfo::new();
        lfo.prepare(48_000.0);
        lfo.sync(NoteValue::WHOLE, 120.0, Some(1.0));
        assert_eq!(lfo.phase(), 0.25);

        // The host's clock and ours disagree by a rounding error: nothing happens.
        lfo.sync(NoteValue::WHOLE, 120.0, Some(1.000_001));
        assert_eq!(lfo.phase(), 0.25);

        // The playhead was moved: follow.
        lfo.sync(NoteValue::WHOLE, 120.0, Some(2.0));
        assert_eq!(lfo.phase(), 0.5);

        // Just before and just after the start of a round are neighbours, not opposites.
        lfo.set_phase(0.9999);
        lfo.sync(NoteValue::WHOLE, 120.0, Some(0.0001));
        assert_eq!(lfo.phase(), 0.9999);
    }

    #[test]
    fn a_second_voice_can_run_ahead() {
        let mut lfo = Lfo::new();
        lfo.prepare(48_000.0);
        lfo.set_shape(Shape::Sine);
        assert!(lfo.value_at_offset(0.25) > 0.999, "a quarter round ahead of zero is the peak");
    }

    #[test]
    fn unprepared_it_stays_put_instead_of_producing_nonsense() {
        let mut lfo = Lfo::new();
        lfo.set_rate_hz(5.0);
        assert_eq!(lfo.next(), 0.0);
        assert_eq!(lfo.phase(), 0.0);
    }
}
