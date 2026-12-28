//! Waveshapers: functions that bend the shape of a wave, which adds harmonics.
//!
//! Each takes one sample and returns one sample, and all of them leave quiet signals almost
//! untouched: the louder the input, the stronger the effect. So the usual recipe is
//! `shape(sample * drive)`, with `drive` as the amount.
//!
//! Bending a wave creates frequencies that were not there, and those above half the sample
//! rate fold back down as harsh, unmusical tones ("aliasing"). Run shapers inside an
//! [`Oversampler`](crate::oversample::Oversampler) to keep that away.

/// The classic smooth saturation: rounds peaks off ever more gently, never exceeds ±1.
/// Sounds warm; adds odd harmonics.
#[inline]
pub fn tanh(x: f32) -> f32 {
    x.tanh()
}

/// A cheaper curve with a similar character to [`tanh`], that reaches exactly ±1 at an
/// input of ±1 and stays there.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-1.0, 1.0);
    1.5 * x - 0.5 * x * x * x
}

/// Cuts everything beyond ±1 flat off. Harsh and buzzy.
#[inline]
pub fn hard_clip(x: f32) -> f32 {
    x.clamp(-1.0, 1.0)
}

/// Folds what goes beyond ±1 back inside, like a wave bouncing between two walls. Metallic,
/// and ever brighter with more drive.
#[inline]
pub fn fold(x: f32) -> f32 {
    // A triangle wave with a period of 4 that is `x` itself between -1 and 1.
    let position = (x + 1.0).rem_euclid(4.0);
    if position < 2.0 { position - 1.0 } else { 3.0 - position }
}

/// Treats the upper and lower half of the wave differently, like a tube stage. That adds
/// even harmonics, which sound fuller than the odd ones of a symmetric curve.
///
/// `bias` from `0.0` (the same as [`tanh`]) to `1.0` (very lopsided). The output has no
/// constant offset when the input is silent, but a wave that is bent more on one side is
/// off-centre: follow it with a [`DcBlocker`](crate::filters::DcBlocker).
#[inline]
pub fn asymmetric(x: f32, bias: f32) -> f32 {
    let bias = bias.clamp(0.0, 1.0) * 0.5;
    (x + bias).tanh() - bias.tanh()
}

#[cfg(test)]
mod tests {
    use super::*;

    type Shaper = fn(f32) -> f32;
    const SHAPERS: [(&str, Shaper); 4] =
        [("tanh", tanh), ("soft_clip", soft_clip), ("hard_clip", hard_clip), ("fold", fold)];

    #[test]
    fn every_shaper_stays_within_one_and_keeps_silence_silent() {
        for (name, shape) in SHAPERS {
            assert_eq!(shape(0.0), 0.0, "{name}");
            for step in -1000..=1000 {
                let x = step as f32 * 0.05;
                let y = shape(x);
                assert!(y.abs() <= 1.0 + 1e-6, "{name}({x}) = {y}");
            }
        }
    }

    #[test]
    fn every_shaper_is_symmetric_and_gentle_on_quiet_signals() {
        for (name, shape) in SHAPERS {
            for x in [0.01, 0.3, 0.9, 1.7, 6.0] {
                assert!((shape(-x) + shape(x)).abs() < 1e-6, "{name} at {x}");
            }
            let slope = shape(0.001) / 0.001;
            assert!((0.999..=1.501).contains(&slope), "{name} has a slope of {slope} at zero");
        }
    }

    #[test]
    fn soft_clip_arrives_at_one_without_a_corner() {
        assert_eq!(soft_clip(1.0), 1.0);
        assert_eq!(soft_clip(3.0), 1.0);
        assert!(soft_clip(0.99) > 0.9995, "flat at the top");
    }

    #[test]
    fn fold_bounces_between_the_walls() {
        assert_eq!(fold(0.5), 0.5);
        assert_eq!(fold(1.5), 0.5);
        assert_eq!(fold(2.0), 0.0);
        assert_eq!(fold(3.0), -1.0);
        assert_eq!(fold(-1.5), -0.5);
        assert!((fold(4.3) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn asymmetric_bends_one_side_more() {
        assert_eq!(asymmetric(0.0, 0.8), 0.0, "silence stays silence");
        assert_eq!(asymmetric(0.7, 0.0), tanh(0.7));
        let (up, down) = (asymmetric(1.0, 1.0), asymmetric(-1.0, 1.0));
        assert!(up < -down, "the top is squashed more: {up} against {down}");
    }
}
