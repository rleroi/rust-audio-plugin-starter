//! The envelope of a note: how its loudness (or anything else) moves from key down to
//! silence.

/// The four settings of an [`Adsr`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdsrSettings {
    /// How long the rise to full level takes after the key goes down, in milliseconds.
    pub attack_ms: f32,
    /// How long the fall to the sustain level takes, in milliseconds.
    pub decay_ms: f32,
    /// The level at which the note stays while the key is held, from 0 to 1.
    pub sustain: f32,
    /// How long the fall to silence takes after the key is let go, in milliseconds.
    pub release_ms: f32,
}

impl Default for AdsrSettings {
    fn default() -> Self {
        Self { attack_ms: 5.0, decay_ms: 200.0, sustain: 0.7, release_ms: 300.0 }
    }
}

impl AdsrSettings {
    /// The level `seconds` after the key went down, for a key that is let go after
    /// `held_seconds`. Plain math without memory, for drawing the envelope in an editor.
    pub fn level_at(&self, seconds: f32, held_seconds: f32) -> f32 {
        let (attack, decay, release) =
            (self.attack_ms * 0.001, self.decay_ms * 0.001, self.release_ms * 0.001);
        let sustain = self.sustain.clamp(0.0, 1.0);
        let held_level = |seconds: f32| {
            if seconds < attack {
                seconds / attack
            } else {
                sustain + (1.0 - sustain) * fall(seconds - attack, decay)
            }
        };
        if seconds < 0.0 {
            0.0
        } else if seconds <= held_seconds {
            held_level(seconds)
        } else {
            held_level(held_seconds) * fall(seconds - held_seconds, release)
        }
    }
}

/// How much of a fall is left after `seconds`, for a fall that takes `duration`: from 1 down
/// to a thousandth (-60 dB), along the curve of everything that dies away in nature.
fn fall(seconds: f32, duration: f32) -> f32 {
    if duration <= 0.0 { 0.0 } else { (-FALL * seconds / duration).exp() }
}

/// The natural logarithm of a thousand: a fall is over when a thousandth is left.
const FALL: f32 = 6.907_755;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Idle,
    Attack,
    Decay,
    Release,
}

/// An attack-decay-sustain-release envelope generator.
///
/// ```
/// use dsp_kit::adsr::{Adsr, AdsrSettings};
///
/// let mut envelope = Adsr::new();
/// envelope.set(&AdsrSettings::default(), 48_000.0);
///
/// envelope.note_on();
/// let level = envelope.next(); // once per sample: multiply your sound by it
/// # assert!(level > 0.0);
/// envelope.note_off();
/// // Keep calling `next` until `is_active()` says the note has died away.
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct Adsr {
    stage: Stage,
    level: f32,
    attack_step: f32,
    decay: f32,
    sustain: f32,
    release: f32,
}

impl Adsr {
    /// Below this level (-80 dB) a released note counts as finished.
    const SILENCE: f32 = 1.0e-4;

    pub const fn new() -> Self {
        Self {
            stage: Stage::Idle,
            level: 0.0,
            attack_step: 1.0,
            decay: 0.0,
            sustain: 1.0,
            release: 0.0,
        }
    }

    /// Apply settings. Cheap enough to call for every block; a sounding note follows along.
    pub fn set(&mut self, settings: &AdsrSettings, sample_rate: f32) {
        let samples = |ms: f32| (ms * 0.001 * sample_rate).max(1.0);
        self.attack_step = 1.0 / samples(settings.attack_ms);
        // The factor per sample that leaves a thousandth after the whole time.
        self.decay = (-FALL / samples(settings.decay_ms)).exp();
        self.release = (-FALL / samples(settings.release_ms)).exp();
        self.sustain = settings.sustain.clamp(0.0, 1.0);
    }

    /// The key went down. Rises from wherever the level is, so a note played again before
    /// it has died away does not click.
    pub fn note_on(&mut self) {
        self.stage = Stage::Attack;
    }

    /// The key was let go.
    pub fn note_off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }

    /// Silence at once.
    pub fn reset(&mut self) {
        self.stage = Stage::Idle;
        self.level = 0.0;
    }

    /// Is the note still sounding? When this turns false, the voice is free again.
    pub fn is_active(&self) -> bool {
        self.stage != Stage::Idle
    }

    /// Has the key been let go (or was it never down)?
    pub fn is_released(&self) -> bool {
        matches!(self.stage, Stage::Release | Stage::Idle)
    }

    /// The level right now, without moving on.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// The level for the next sample, from 0 to 1.
    #[inline]
    #[allow(clippy::should_implement_trait)] // not an iterator: it never ends
    pub fn next(&mut self) -> f32 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += self.attack_step;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level = self.sustain + (self.level - self.sustain) * self.decay;
                // Close enough: arrive, and simply stay there.
                if (self.level - self.sustain).abs() < Self::SILENCE * 0.1 {
                    self.level = self.sustain;
                }
                // Without sustain, a note is over once it has decayed.
                if self.level < Self::SILENCE {
                    self.reset();
                }
            }
            Stage::Release => {
                self.level *= self.release;
                if self.level < Self::SILENCE {
                    self.reset();
                }
            }
        }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RATE: f32 = 48_000.0;

    fn envelope(settings: &AdsrSettings) -> Adsr {
        let mut envelope = Adsr::new();
        envelope.set(settings, SAMPLE_RATE);
        envelope
    }

    fn run(envelope: &mut Adsr, num_samples: usize) -> f32 {
        (0..num_samples).fold(envelope.level(), |_, _| envelope.next())
    }

    #[test]
    fn a_note_rises_falls_to_the_sustain_level_and_dies_away_after_the_key() {
        let settings =
            AdsrSettings { attack_ms: 10.0, decay_ms: 100.0, sustain: 0.5, release_ms: 200.0 };
        let mut envelope = envelope(&settings);
        assert!(!envelope.is_active());
        assert_eq!(envelope.next(), 0.0, "silent before the key goes down");

        envelope.note_on();
        assert!((run(&mut envelope, 240) - 0.5).abs() < 0.01, "half-way up, half-way the attack");
        assert_eq!(run(&mut envelope, 240), 1.0, "at the top when the attack time is over");
        assert!((run(&mut envelope, 4_800) - 0.5).abs() < 0.001, "at the sustain level");
        assert_eq!(run(&mut envelope, 48_000), run(&mut envelope, 1), "and staying there");
        assert!(envelope.is_active() && !envelope.is_released());

        envelope.note_off();
        assert!(envelope.is_released());
        let after_release = run(&mut envelope, 9_600);
        assert!(after_release < 0.001 && envelope.is_active(), "{after_release}");
        run(&mut envelope, 9_600);
        assert!(!envelope.is_active(), "finished a little later");
        assert_eq!(envelope.level(), 0.0);
    }

    #[test]
    fn without_sustain_a_note_ends_by_itself() {
        let settings =
            AdsrSettings { attack_ms: 1.0, decay_ms: 100.0, sustain: 0.0, release_ms: 100.0 };
        let mut envelope = envelope(&settings);
        envelope.note_on();
        run(&mut envelope, 9_600);
        assert!(!envelope.is_active());
        assert_eq!(envelope.level(), 0.0);
    }

    #[test]
    fn playing_a_note_again_rises_from_where_it_was() {
        let mut envelope = envelope(&AdsrSettings::default());
        envelope.note_on();
        run(&mut envelope, 4_800);
        envelope.note_off();
        let before = run(&mut envelope, 480);
        envelope.note_on();
        let after = envelope.next();
        assert!(after > before && after - before < 0.01, "{before} then {after}");
    }

    #[test]
    fn the_drawn_envelope_is_the_one_that_sounds() {
        let settings =
            AdsrSettings { attack_ms: 20.0, decay_ms: 150.0, sustain: 0.4, release_ms: 250.0 };
        let mut envelope = envelope(&settings);
        envelope.note_on();
        let held = 0.3;
        for sample in 0..36_000 {
            if sample == (held * SAMPLE_RATE) as usize {
                envelope.note_off();
            }
            let level = envelope.next();
            let seconds = (sample + 1) as f32 / SAMPLE_RATE;
            let drawn = settings.level_at(seconds, held);
            assert!((level - drawn).abs() < 0.005, "at {seconds} s: {level} sounds, {drawn} drawn");
        }
    }

    #[test]
    fn zero_times_do_not_break_anything() {
        let settings =
            AdsrSettings { attack_ms: 0.0, decay_ms: 0.0, sustain: 0.3, release_ms: 0.0 };
        let mut envelope = envelope(&settings);
        envelope.note_on();
        assert_eq!(envelope.next(), 1.0);
        assert!((run(&mut envelope, 4) - 0.3).abs() < 0.001);
        envelope.note_off();
        run(&mut envelope, 4);
        assert!(!envelope.is_active());
        assert!(settings.level_at(0.1, 1.0).is_finite());
    }
}
