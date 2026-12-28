//! Envelopes: how loud a signal is over time.

use crate::math::{flush_denormal, one_pole_coefficient};

/// Follows the level of a signal: rises quickly when it gets louder, falls slowly when it
/// gets quieter.
///
/// The heart of compressors, gates, auto-wahs and anything else that reacts to loudness.
/// Feed it levels (a sample's `abs()`, or a level in dB), one per sample.
///
/// ```
/// use dsp_kit::envelope::EnvelopeFollower;
///
/// let mut follower = EnvelopeFollower::new();
/// follower.set_times(1.0, 100.0, 48_000.0); // attack 1 ms, release 100 ms
///
/// let mut level = 0.0;
/// for _ in 0..480 {
///     level = follower.process(1.0); // 10 ms of a loud signal
/// }
/// assert!(level > 0.99, "ten times the attack time: fully there");
///
/// for _ in 0..480 {
///     level = follower.process(0.0); // 10 ms of silence
/// }
/// assert!(level > 0.85, "a tenth of the release time: hardly fallen");
/// ```
#[derive(Debug, Clone, Copy)]
pub struct EnvelopeFollower {
    attack: f32,
    release: f32,
    level: f32,
}

impl EnvelopeFollower {
    /// Follows instantly until [`set_times`](Self::set_times) is called.
    pub const fn new() -> Self {
        Self { attack: 1.0, release: 1.0, level: 0.0 }
    }

    /// Set how long rising (`attack_ms`) and falling (`release_ms`) take: the time to cover
    /// about two thirds of the way. Cheap enough to call for every block.
    pub fn set_times(&mut self, attack_ms: f32, release_ms: f32, sample_rate: f32) {
        self.attack = one_pole_coefficient(attack_ms, sample_rate);
        self.release = one_pole_coefficient(release_ms, sample_rate);
    }

    /// Start again from zero.
    pub fn reset(&mut self) {
        self.level = 0.0;
    }

    /// Start again from `level`.
    pub fn reset_to(&mut self, level: f32) {
        self.level = level;
    }

    /// Feed in the level of one sample, get the followed level back.
    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let coefficient = if input > self.level { self.attack } else { self.release };
        self.level = flush_denormal(self.level + (input - self.level) * coefficient);
        self.level
    }

    /// The followed level right now.
    pub fn level(&self) -> f32 {
        self.level
    }
}

impl Default for EnvelopeFollower {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_and_release_take_the_time_they_say() {
        let mut follower = EnvelopeFollower::new();
        follower.set_times(10.0, 100.0, 48_000.0);

        let mut level = 0.0;
        for _ in 0..480 {
            level = follower.process(1.0);
        }
        assert!((level - 0.632).abs() < 0.01, "after one attack time: {level}");

        follower.reset_to(1.0);
        for _ in 0..4800 {
            level = follower.process(0.0);
        }
        assert!((level - 0.368).abs() < 0.01, "after one release time: {level}");
    }

    #[test]
    fn without_times_it_follows_instantly() {
        let mut follower = EnvelopeFollower::new();
        assert!((follower.process(0.7) - 0.7).abs() < 1e-6);
        assert!((follower.process(0.2) - 0.2).abs() < 1e-6);
        assert!((follower.level() - 0.2).abs() < 1e-6);
    }

    #[test]
    fn it_settles_on_exactly_zero() {
        let mut follower = EnvelopeFollower::new();
        follower.set_times(1.0, 5.0, 48_000.0);
        follower.process(1.0);
        let mut level = 1.0;
        for _ in 0..48_000 {
            level = follower.process(0.0);
        }
        assert_eq!(level, 0.0, "no denormal numbers left behind");
    }
}
