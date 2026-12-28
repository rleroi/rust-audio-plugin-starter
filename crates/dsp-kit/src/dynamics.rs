//! Dynamics: deciding how loud something should be, depending on how loud it is.

/// The curve of a compressor: how much to turn down a signal of a given level.
///
/// This is only the *decision*. It has no memory and no sound of its own, which makes it easy
/// to test, and lets an editor draw exactly the curve that the DSP uses. A complete
/// compressor measures the level, asks this, smooths the answer over time
/// ([`EnvelopeFollower`](crate::envelope::EnvelopeFollower)) and applies it as a gain: see
/// the `compressor` example.
///
/// ```
/// use dsp_kit::dynamics::GainComputer;
///
/// // Above -20 dB, every 4 dB more at the input gives only 1 dB more at the output.
/// let curve = GainComputer { threshold_db: -20.0, ratio: 4.0, knee_db: 0.0 };
///
/// assert_eq!(curve.gain_db(-30.0), 0.0);  // below the threshold: left alone
/// assert_eq!(curve.gain_db(-12.0), -6.0); // 8 dB over: comes out 2 dB over, so 6 dB down
/// assert_eq!(curve.output_db(-12.0), -18.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GainComputer {
    /// The level above which the signal is turned down, in dB.
    pub threshold_db: f32,
    /// How strongly: `4.0` means 4 dB over the threshold comes out as 1 dB over.
    /// `1.0` does nothing, `f32::INFINITY` is a limiter.
    pub ratio: f32,
    /// The width of the region around the threshold where the curve bends gradually, in dB.
    /// `0.0` gives a sharp corner ("hard knee").
    pub knee_db: f32,
}

impl GainComputer {
    /// The gain for a signal at `level_db`, in dB: zero or negative.
    #[inline]
    pub fn gain_db(&self, level_db: f32) -> f32 {
        // How much of the level above the threshold is taken away: 0 for 1:1, 1 for a limiter.
        let slope = 1.0 - 1.0 / self.ratio.max(1.0);
        let over = level_db - self.threshold_db;
        let knee = self.knee_db.max(0.0);

        if 2.0 * over <= -knee {
            0.0
        } else if 2.0 * over < knee {
            // Inside the knee: a parabola that joins the two straight parts smoothly.
            let into_knee = over + knee / 2.0;
            -slope * into_knee * into_knee / (2.0 * knee)
        } else {
            -slope * over
        }
    }

    /// The level that comes out for a signal that goes in at `level_db`. For drawing the curve.
    pub fn output_db(&self, level_db: f32) -> f32 {
        level_db + self.gain_db(level_db)
    }
}

impl Default for GainComputer {
    /// Does nothing: a ratio of 1.
    fn default() -> Self {
        Self { threshold_db: 0.0, ratio: 1.0, knee_db: 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hard_knee_has_two_straight_parts() {
        let curve = GainComputer { threshold_db: -18.0, ratio: 3.0, knee_db: 0.0 };
        assert_eq!(curve.gain_db(-60.0), 0.0);
        assert_eq!(curve.gain_db(-18.0), 0.0);
        assert!((curve.gain_db(-9.0) + 6.0).abs() < 1e-5, "9 dB over at 3:1 leaves 3 dB");
        assert!((curve.output_db(0.0) + 12.0).abs() < 1e-5);
    }

    #[test]
    fn a_soft_knee_bends_gradually_and_joins_both_parts() {
        let hard = GainComputer { threshold_db: -20.0, ratio: 4.0, knee_db: 0.0 };
        let soft = GainComputer { knee_db: 12.0, ..hard };

        // Outside the knee the two agree.
        assert_eq!(soft.gain_db(-26.0), 0.0);
        assert!((soft.gain_db(-14.0) - hard.gain_db(-14.0)).abs() < 1e-5);
        assert!((soft.gain_db(0.0) - hard.gain_db(0.0)).abs() < 1e-5);
        // Inside, the soft one already works below the threshold...
        assert!(soft.gain_db(-22.0) < 0.0);
        // ...and nowhere does the curve jump or turn back.
        let mut previous = soft.gain_db(-40.0);
        for step in 1..=400 {
            let gain = soft.gain_db(-40.0 + step as f32 * 0.1);
            assert!(gain <= previous && previous - gain < 0.1, "at step {step}");
            previous = gain;
        }
    }

    #[test]
    fn a_limiter_lets_nothing_past_the_threshold() {
        let limiter = GainComputer { threshold_db: -6.0, ratio: f32::INFINITY, knee_db: 0.0 };
        assert_eq!(limiter.output_db(0.0), -6.0);
        assert_eq!(limiter.output_db(12.0), -6.0);
        assert_eq!(limiter.output_db(-10.0), -10.0);
    }

    #[test]
    fn nonsense_settings_do_no_harm() {
        let expander = GainComputer { threshold_db: -20.0, ratio: 0.5, knee_db: -3.0 };
        assert_eq!(expander.gain_db(0.0), 0.0, "ratios below 1 count as 1");
        assert_eq!(GainComputer::default().gain_db(10.0), 0.0);
    }
}
