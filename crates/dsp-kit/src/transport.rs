//! The host's clock: tempo, play state and song position.

/// Where the host's timeline is at the start of the current block.
///
/// Not every host provides every field, hence the `Option`s. Always have a fallback.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transport {
    /// Is the timeline running?
    pub playing: bool,
    /// Is the host recording?
    pub recording: bool,
    /// Tempo in beats (quarter notes) per minute.
    pub tempo_bpm: Option<f64>,
    /// Time signature as `(numerator, denominator)`, e.g. `(3, 4)`.
    pub time_signature: Option<(u32, u32)>,
    /// Song position in quarter notes since the start of the song.
    pub position_beats: Option<f64>,
    /// Song position in samples since the start of the song.
    pub position_samples: Option<i64>,
    /// Position of the start of the current bar, in quarter notes.
    pub bar_start_beats: Option<f64>,
    /// The loop region in quarter notes as `(start, end)`, when looping is on.
    pub loop_range_beats: Option<(f64, f64)>,
}

impl Transport {
    /// The tempo assumed when the host does not tell us.
    pub const DEFAULT_TEMPO_BPM: f64 = 120.0;

    /// A stopped timeline that knows nothing: what a simple host or a test provides.
    pub const fn stopped() -> Self {
        Self {
            playing: false,
            recording: false,
            tempo_bpm: None,
            time_signature: None,
            position_beats: None,
            position_samples: None,
            bar_start_beats: None,
            loop_range_beats: None,
        }
    }

    /// A playing timeline at the given tempo, positioned at the start of the song. Handy in
    /// tests.
    pub const fn playing_at(tempo_bpm: f64) -> Self {
        Self {
            playing: true,
            recording: false,
            tempo_bpm: Some(tempo_bpm),
            time_signature: Some((4, 4)),
            position_beats: Some(0.0),
            position_samples: Some(0),
            bar_start_beats: Some(0.0),
            loop_range_beats: None,
        }
    }

    /// The host's tempo, or 120 BPM when the host does not provide one.
    pub fn tempo_bpm_or_default(&self) -> f64 {
        self.tempo_bpm.filter(|bpm| *bpm > 0.0).unwrap_or(Self::DEFAULT_TEMPO_BPM)
    }

    /// How many beats (quarter notes) pass during one sample.
    pub fn beats_per_sample(&self, sample_rate: f32) -> f64 {
        self.tempo_bpm_or_default() / 60.0 / f64::from(sample_rate)
    }

    /// How many samples one beat (quarter note) lasts.
    pub fn samples_per_beat(&self, sample_rate: f32) -> f64 {
        f64::from(sample_rate) * 60.0 / self.tempo_bpm_or_default()
    }

    /// The same timeline, `num_frames` samples later. Tests and offline rendering use this to
    /// move from one block to the next.
    #[must_use]
    pub fn advanced_by(mut self, num_frames: usize, sample_rate: f32) -> Self {
        if !self.playing {
            return self;
        }
        let beats = self.beats_per_sample(sample_rate) * num_frames as f64;
        if let Some(position) = &mut self.position_beats {
            *position += beats;
        }
        if let Some(position) = &mut self.position_samples {
            *position += num_frames as i64;
        }
        if let (Some(position), Some(bar_start), Some((numerator, denominator))) =
            (self.position_beats, &mut self.bar_start_beats, self.time_signature)
        {
            let beats_per_bar = f64::from(numerator) * 4.0 / f64::from(denominator.max(1));
            if beats_per_bar > 0.0 {
                *bar_start = (position / beats_per_bar).floor() * beats_per_bar;
            }
        }
        self
    }
}

impl Default for Transport {
    fn default() -> Self {
        Self::stopped()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_120_bpm() {
        assert_eq!(Transport::stopped().tempo_bpm_or_default(), 120.0);
        let broken = Transport { tempo_bpm: Some(0.0), ..Transport::stopped() };
        assert_eq!(broken.tempo_bpm_or_default(), 120.0);
    }

    #[test]
    fn one_beat_at_120_bpm_is_half_a_second() {
        let transport = Transport::playing_at(120.0);
        assert_eq!(transport.samples_per_beat(48_000.0), 24_000.0);
    }

    #[test]
    fn advancing_moves_the_position_only_while_playing() {
        let playing = Transport::playing_at(120.0).advanced_by(24_000, 48_000.0);
        assert_eq!(playing.position_beats, Some(1.0));
        assert_eq!(playing.position_samples, Some(24_000));

        let stopped = Transport::stopped().advanced_by(24_000, 48_000.0);
        assert_eq!(stopped, Transport::stopped());
    }

    #[test]
    fn advancing_tracks_the_bar_start() {
        // 5 beats into a 4/4 song we are one beat into the second bar.
        let transport = Transport::playing_at(120.0).advanced_by(5 * 24_000, 48_000.0);
        assert_eq!(transport.bar_start_beats, Some(4.0));
    }
}
