//! Parameter smoothing: turn sudden jumps into short ramps.
//!
//! When a knob moves, the new value arrives all at once. Applying it immediately puts a step
//! into the audio, which you hear as a click ("zipper noise" while dragging). A [`Smoother`]
//! glides to the new value over a few milliseconds instead.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Curve {
    Linear,
    Logarithmic,
}

/// Glides towards a target value over a fixed time.
///
/// ```
/// use dsp_kit::Smoother;
///
/// let mut gain = Smoother::linear(10.0); // 10 ms ramps
/// gain.prepare(48_000.0);
///
/// gain.set_target(1.0); // the first target after prepare/reset is reached immediately
/// assert_eq!(gain.next(), 1.0);
///
/// gain.set_target(0.0); // later changes ramp
/// let first = gain.next();
/// assert!(first < 1.0 && first > 0.99);
/// ```
#[derive(Debug, Clone)]
pub struct Smoother {
    curve: Curve,
    time_ms: f32,
    ramp_samples: u32,
    current: f32,
    target: f32,
    /// Linear: added every sample. Logarithmic: multiplied every sample.
    step: f32,
    remaining: u32,
    /// The next `set_target` jumps instead of ramping. Set by `prepare` and `reset`, so a plugin
    /// starts at its saved values instead of fading in from the defaults.
    jump_next: bool,
}

impl Smoother {
    /// Moves in a straight line. The right choice for gains, mix amounts and most other things.
    pub const fn linear(time_ms: f32) -> Self {
        Self::new(Curve::Linear, time_ms)
    }

    /// Moves in equal *ratios* instead of equal steps, which sounds even for frequencies
    /// (100 Hz -> 200 Hz takes as long as 1000 Hz -> 2000 Hz).
    ///
    /// Only works for values above zero. Other values are reached with a jump.
    pub const fn logarithmic(time_ms: f32) -> Self {
        Self::new(Curve::Logarithmic, time_ms)
    }

    const fn new(curve: Curve, time_ms: f32) -> Self {
        Self {
            curve,
            time_ms,
            ramp_samples: 0,
            current: 0.0,
            target: 0.0,
            step: 0.0,
            remaining: 0,
            jump_next: true,
        }
    }

    /// Tell the smoother the sample rate, so it knows how many samples its time is. Also resets.
    ///
    /// Until this is called, every change is a jump.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.ramp_samples = (self.time_ms * 0.001 * sample_rate).round().max(0.0) as u32;
        self.reset();
    }

    /// Stop gliding. The next [`set_target`](Self::set_target) is reached immediately.
    pub fn reset(&mut self) {
        self.current = self.target;
        self.remaining = 0;
        self.jump_next = true;
    }

    /// Set the value to glide to. Call this once per block with the current parameter value.
    pub fn set_target(&mut self, target: f32) {
        debug_assert!(target.is_finite(), "smoother target must be a finite number");

        if self.jump_next {
            self.jump_next = false;
            self.jump_to(target);
            return;
        }
        if target == self.target {
            return;
        }
        if self.ramp_samples == 0 {
            self.jump_to(target);
            return;
        }

        match self.curve {
            Curve::Linear => {
                self.step = (target - self.current) / self.ramp_samples as f32;
            }
            Curve::Logarithmic => {
                if self.current <= 0.0 || target <= 0.0 {
                    self.jump_to(target);
                    return;
                }
                self.step = (target / self.current).powf(1.0 / self.ramp_samples as f32);
            }
        }
        self.target = target;
        self.remaining = self.ramp_samples;
    }

    /// Go to a value right now, without gliding.
    pub fn jump_to(&mut self, value: f32) {
        self.current = value;
        self.target = value;
        self.remaining = 0;
    }

    /// The value for the next sample. Call exactly once per sample.
    #[inline]
    #[allow(clippy::should_implement_trait)] // not an iterator: it never ends
    pub fn next(&mut self) -> f32 {
        if self.remaining == 0 {
            return self.current;
        }
        self.remaining -= 1;
        if self.remaining == 0 {
            // Land exactly on the target instead of accumulating rounding errors.
            self.current = self.target;
        } else {
            match self.curve {
                Curve::Linear => self.current += self.step,
                Curve::Logarithmic => self.current *= self.step,
            }
        }
        self.current
    }

    /// Write the values for a whole block. Same as calling [`next`](Self::next) for every
    /// element.
    pub fn fill(&mut self, block: &mut [f32]) {
        if self.remaining == 0 {
            block.fill(self.current);
        } else {
            for value in block {
                *value = self.next();
            }
        }
    }

    /// Advance by `num_samples` without looking at the values, and return the last one.
    pub fn skip(&mut self, num_samples: usize) -> f32 {
        if num_samples as u64 >= u64::from(self.remaining) {
            self.jump_to(self.target);
        } else {
            for _ in 0..num_samples {
                self.next();
            }
        }
        self.current
    }

    /// The most recent value, without advancing.
    pub fn current(&self) -> f32 {
        self.current
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Is the value still on its way to the target?
    pub fn is_smoothing(&self) -> bool {
        self.remaining > 0
    }
}

impl Default for Smoother {
    /// Linear, 20 ms: fast enough to feel instant, slow enough to never click.
    fn default() -> Self {
        Self::linear(20.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_target_after_prepare_is_a_jump() {
        let mut smoother = Smoother::linear(10.0);
        smoother.prepare(48_000.0);
        smoother.set_target(0.25);
        assert!(!smoother.is_smoothing());
        assert_eq!(smoother.next(), 0.25);
    }

    #[test]
    fn linear_ramp_arrives_exactly_on_time() {
        let mut smoother = Smoother::linear(1.0); // 48 samples
        smoother.prepare(48_000.0);
        smoother.set_target(0.0);
        smoother.set_target(1.0);

        let values: Vec<f32> = (0..48).map(|_| smoother.next()).collect();
        assert!(values.windows(2).all(|pair| pair[1] > pair[0]), "must rise steadily");
        assert!((values[23] - 0.5).abs() < 1e-5);
        assert_eq!(values[47], 1.0);
        assert!(!smoother.is_smoothing());
        assert_eq!(smoother.next(), 1.0);
    }

    #[test]
    fn logarithmic_ramp_moves_in_equal_ratios() {
        let mut smoother = Smoother::logarithmic(1.0); // 48 samples
        smoother.prepare(48_000.0);
        smoother.set_target(100.0);
        smoother.set_target(400.0);

        let values: Vec<f32> = (0..48).map(|_| smoother.next()).collect();
        // Halfway through an equal-ratio ramp from 100 to 400 we are at 200, not 250.
        assert!((values[23] - 200.0).abs() < 0.5, "{}", values[23]);
        assert_eq!(values[47], 400.0);
    }

    #[test]
    fn logarithmic_jumps_when_zero_is_involved() {
        let mut smoother = Smoother::logarithmic(1.0);
        smoother.prepare(48_000.0);
        smoother.set_target(0.0);
        smoother.set_target(100.0);
        assert_eq!(smoother.next(), 100.0);
    }

    #[test]
    fn reset_makes_the_next_target_a_jump_again() {
        let mut smoother = Smoother::linear(10.0);
        smoother.prepare(48_000.0);
        smoother.set_target(0.0);
        smoother.set_target(1.0);
        smoother.next();
        assert!(smoother.is_smoothing());

        smoother.reset();
        smoother.set_target(0.5);
        assert_eq!(smoother.next(), 0.5);
    }

    #[test]
    fn retargeting_midway_continues_from_the_current_value() {
        let mut smoother = Smoother::linear(1.0);
        smoother.prepare(48_000.0);
        smoother.set_target(0.0);
        smoother.set_target(1.0);
        let midway = smoother.skip(24);
        smoother.set_target(0.0);
        let next = smoother.next();
        assert!(next < midway && next > midway - 0.05);
    }

    #[test]
    fn fill_and_skip_match_next() {
        let make = || {
            let mut smoother = Smoother::linear(1.0);
            smoother.prepare(48_000.0);
            smoother.set_target(0.0);
            smoother.set_target(1.0);
            smoother
        };

        let mut by_next = make();
        let expected: Vec<f32> = (0..64).map(|_| by_next.next()).collect();

        let mut by_fill = make();
        let mut block = [0.0; 64];
        by_fill.fill(&mut block);
        assert_eq!(block.to_vec(), expected);

        let mut by_skip = make();
        assert_eq!(by_skip.skip(10), expected[9]);
        assert_eq!(by_skip.skip(1000), 1.0);
    }

    #[test]
    fn without_prepare_every_change_is_a_jump() {
        let mut smoother = Smoother::linear(10.0);
        smoother.set_target(1.0);
        smoother.set_target(2.0);
        assert_eq!(smoother.next(), 2.0);
    }
}
