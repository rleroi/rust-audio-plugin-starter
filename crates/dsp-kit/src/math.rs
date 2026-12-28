//! Small conversions that every audio project needs.

/// Levels below this are treated as silence when converting to decibels.
pub const SILENCE_DB: f32 = -100.0;

/// Decibels to a gain factor: `0 dB -> 1.0`, `-6 dB -> ~0.5`, `+6 dB -> ~2.0`.
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10.0_f32.powf(db * 0.05)
}

/// A gain factor to decibels. Never goes below [`SILENCE_DB`], so silence does not turn into
/// negative infinity.
#[inline]
pub fn gain_to_db(gain: f32) -> f32 {
    if gain > 1.0e-5 { 20.0 * gain.log10() } else { SILENCE_DB }
}

/// MIDI note number to frequency in Hz (A4 = note 69 = 440 Hz). Fractions are allowed, which is
/// how pitch bend and detune work.
#[inline]
pub fn midi_note_to_hz(note: f32) -> f32 {
    440.0 * semitones_to_ratio(note - 69.0)
}

/// Frequency in Hz to a (fractional) MIDI note number.
#[inline]
pub fn hz_to_midi_note(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// A pitch interval in semitones to a frequency ratio: `12 -> 2.0`, `-12 -> 0.5`.
#[inline]
pub fn semitones_to_ratio(semitones: f32) -> f32 {
    2.0_f32.powf(semitones / 12.0)
}

/// Milliseconds to a (fractional) number of samples.
#[inline]
pub fn ms_to_samples(ms: f32, sample_rate: f32) -> f32 {
    ms * 0.001 * sample_rate
}

/// Linear interpolation: `t = 0` gives `a`, `t = 1` gives `b`.
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Gains for an equal-power crossfade between a dry and a wet signal, as `(dry, wet)`.
///
/// With a plain linear mix the result sounds quieter around 50%. This keeps the loudness
/// constant: `mix = 0` is all dry, `mix = 1` is all wet.
#[inline]
pub fn equal_power_mix(mix: f32) -> (f32, f32) {
    let angle = mix.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    (angle.cos(), angle.sin())
}

/// Replace numbers that are too small to matter by exactly zero.
///
/// Feedback loops (delays, filters, envelopes) decay towards zero but never quite reach it.
/// The leftovers become "denormal" numbers, which some CPUs process up to 100 times slower.
/// Call this on the value you feed back.
#[inline]
pub fn flush_denormal(value: f32) -> f32 {
    if value.abs() < 1.0e-20 { 0.0 } else { value }
}

/// The coefficient of a one-pole smoothing filter that covers ~63% of a step in `time_ms`.
///
/// Use it as `state += (target - state) * coefficient`. A time of zero gives `1.0` (no smoothing).
#[inline]
pub fn one_pole_coefficient(time_ms: f32, sample_rate: f32) -> f32 {
    let samples = ms_to_samples(time_ms, sample_rate);
    if samples <= 0.0 { 1.0 } else { 1.0 - (-1.0 / samples).exp() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1.0e-4
    }

    #[test]
    fn decibel_conversions() {
        assert!(close(db_to_gain(0.0), 1.0));
        assert!(close(db_to_gain(20.0), 10.0));
        assert!(close(db_to_gain(-6.0206), 0.5));
        assert!(close(gain_to_db(1.0), 0.0));
        assert!(close(gain_to_db(0.5), -6.0206));
        assert_eq!(gain_to_db(0.0), SILENCE_DB);
        assert_eq!(gain_to_db(-1.0), SILENCE_DB);
    }

    #[test]
    fn pitch_conversions() {
        assert!(close(midi_note_to_hz(69.0), 440.0));
        assert!(close(midi_note_to_hz(81.0), 880.0));
        assert!(close(midi_note_to_hz(60.0), 261.6256));
        assert!(close(hz_to_midi_note(440.0), 69.0));
        assert!(close(semitones_to_ratio(12.0), 2.0));
        assert!(close(semitones_to_ratio(-12.0), 0.5));
    }

    #[test]
    fn equal_power_mix_keeps_power_constant() {
        for step in 0..=10 {
            let (dry, wet) = equal_power_mix(step as f32 / 10.0);
            assert!(close(dry * dry + wet * wet, 1.0));
        }
        assert!(close(equal_power_mix(0.0).0, 1.0));
        assert!(close(equal_power_mix(1.0).1, 1.0));
    }

    #[test]
    fn denormals_are_flushed_and_normal_values_kept() {
        assert_eq!(flush_denormal(1.0e-30), 0.0);
        assert_eq!(flush_denormal(-1.0e-30), 0.0);
        assert_eq!(flush_denormal(1.0e-10), 1.0e-10);
        assert_eq!(flush_denormal(-0.5), -0.5);
    }

    #[test]
    fn one_pole_coefficient_reaches_63_percent_after_its_time() {
        let coefficient = one_pole_coefficient(10.0, 48_000.0);
        let mut state = 0.0;
        for _ in 0..480 {
            state += (1.0 - state) * coefficient;
        }
        assert!((state - 0.632).abs() < 0.005, "{state}");
        assert_eq!(one_pole_coefficient(0.0, 48_000.0), 1.0);
    }
}
