//! Musical time: note lengths, and how long they last at a tempo.
//!
//! Hosts count time in *beats*: one beat is a quarter note. A plugin that follows the song
//! ("a delay of a dotted eighth", "one wobble per bar") turns note lengths into seconds or
//! samples with the tempo from the [`Transport`](crate::Transport).

/// A note length, as musicians write it.
///
/// ```
/// use dsp_kit::NoteValue;
///
/// // At 120 beats per minute a quarter note lasts half a second...
/// assert_eq!(NoteValue::QUARTER.seconds(120.0), 0.5);
/// // ...a dotted eighth three quarters of that...
/// assert_eq!(NoteValue::EIGHTH.dotted().seconds(120.0), 0.375);
/// // ...and an LFO that goes round once per bar turns at half a hertz.
/// assert_eq!(NoteValue::WHOLE.hz(120.0), 0.5);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct NoteValue {
    beats: f64,
}

impl NoteValue {
    /// Four beats: one bar in 4/4.
    pub const WHOLE: Self = Self::from_beats(4.0);
    pub const HALF: Self = Self::from_beats(2.0);
    /// One beat.
    pub const QUARTER: Self = Self::from_beats(1.0);
    pub const EIGHTH: Self = Self::from_beats(0.5);
    pub const SIXTEENTH: Self = Self::from_beats(0.25);
    pub const THIRTY_SECOND: Self = Self::from_beats(0.125);

    /// A length of `beats` quarter notes.
    pub const fn from_beats(beats: f64) -> Self {
        Self { beats }
    }

    /// Half as long again: a dotted quarter lasts one and a half beats.
    #[must_use]
    pub const fn dotted(self) -> Self {
        Self::from_beats(self.beats * 1.5)
    }

    /// Three in the time of two: a quarter triplet lasts two thirds of a beat.
    #[must_use]
    pub const fn triplet(self) -> Self {
        Self::from_beats(self.beats * 2.0 / 3.0)
    }

    /// The length in beats (quarter notes).
    pub const fn beats(self) -> f64 {
        self.beats
    }

    /// The length in seconds at `tempo_bpm` beats per minute.
    pub fn seconds(self, tempo_bpm: f64) -> f64 {
        self.beats * 60.0 / tempo_bpm.max(1.0)
    }

    /// The length in samples.
    pub fn samples(self, tempo_bpm: f64, sample_rate: f32) -> f64 {
        self.seconds(tempo_bpm) * f64::from(sample_rate)
    }

    /// How often this length fits into a second: the rate of an LFO that takes this long for
    /// one round.
    pub fn hz(self, tempo_bpm: f64) -> f64 {
        1.0 / self.seconds(tempo_bpm).max(1.0e-9)
    }

    /// How far into the current note of this length a position in the song is, from `0.0`
    /// (right at the start) up to `1.0`. An LFO that takes this as its phase stays locked to
    /// the song, wherever playback starts.
    pub fn phase_at(self, position_beats: f64) -> f32 {
        (position_beats / self.beats.max(1.0e-9)).rem_euclid(1.0) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_in_beats() {
        assert_eq!(NoteValue::WHOLE.beats(), 4.0);
        assert_eq!(NoteValue::SIXTEENTH.beats(), 0.25);
        assert_eq!(NoteValue::QUARTER.dotted().beats(), 1.5);
        assert!((NoteValue::QUARTER.triplet().beats() * 3.0 - 2.0).abs() < 1e-12);
    }

    #[test]
    fn lengths_in_time() {
        assert_eq!(NoteValue::QUARTER.seconds(60.0), 1.0);
        assert_eq!(NoteValue::EIGHTH.samples(120.0, 48_000.0), 12_000.0);
        assert_eq!(NoteValue::QUARTER.hz(120.0), 2.0);
    }

    #[test]
    fn a_broken_tempo_does_not_divide_by_zero() {
        assert!(NoteValue::QUARTER.seconds(0.0).is_finite());
        assert!(NoteValue::QUARTER.hz(-5.0).is_finite());
    }

    #[test]
    fn the_phase_follows_the_position_in_the_song() {
        assert_eq!(NoteValue::WHOLE.phase_at(0.0), 0.0);
        assert_eq!(NoteValue::WHOLE.phase_at(1.0), 0.25);
        assert_eq!(NoteValue::WHOLE.phase_at(6.0), 0.5, "wraps around every four beats");
        assert_eq!(NoteValue::QUARTER.phase_at(-0.25), 0.75, "also before the song starts");
    }
}
