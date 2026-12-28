//! A tiny random number generator that is safe on the audio thread.

/// Fast, deterministic pseudo random numbers (xorshift32).
///
/// The same seed always gives the same sequence, so noise in tests is reproducible. Good enough
/// for noise, dither and random modulation - not for cryptography.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rng {
    state: u32,
}

impl Rng {
    pub const fn new(seed: u32) -> Self {
        // xorshift gets stuck at zero, so nudge a zero seed.
        Self { state: if seed == 0 { 0x9E37_79B9 } else { seed } }
    }

    /// The next raw 32-bit number.
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// A number in `0.0..1.0`.
    #[inline]
    pub fn next_unipolar(&mut self) -> f32 {
        // 24 random bits fit exactly in an f32.
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// A number in `-1.0..1.0`: white noise.
    #[inline]
    pub fn next_bipolar(&mut self) -> f32 {
        self.next_unipolar() * 2.0 - 1.0
    }
}

impl Default for Rng {
    fn default() -> Self {
        Self::new(0x1234_5678)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_sequence() {
        let (mut a, mut b) = (Rng::new(42), Rng::new(42));
        for _ in 0..100 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
    }

    #[test]
    fn values_stay_in_range_and_are_roughly_centered() {
        let mut rng = Rng::new(1);
        let mut sum = 0.0;
        for _ in 0..100_000 {
            let value = rng.next_bipolar();
            assert!((-1.0..1.0).contains(&value));
            sum += value;
        }
        assert!((sum / 100_000.0).abs() < 0.01);
    }

    #[test]
    fn zero_seed_still_produces_numbers() {
        let mut rng = Rng::new(0);
        assert_ne!(rng.next_u32(), 0);
    }
}
