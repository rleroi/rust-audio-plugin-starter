//! Measurements for your assertions: levels, differences, frequency response, delay.

use crate::host::TestHost;
use dsp_kit::Processor;
use dsp_kit::math::gain_to_db;

pub use dsp_kit::meter::{peak, rms};

/// The largest absolute sample value, in decibels (0 dB = full scale).
pub fn peak_db(signal: &[f32]) -> f32 {
    gain_to_db(peak(signal))
}

/// The RMS level in decibels. A full-scale sine measures about -3 dB.
pub fn rms_db(signal: &[f32]) -> f32 {
    gain_to_db(rms(signal))
}

/// Is every sample quieter than `threshold_db`?
pub fn is_silent(signal: &[f32], threshold_db: f32) -> bool {
    peak_db(signal) < threshold_db
}

/// Is every sample a normal number (no NaN, no infinity)?
pub fn all_finite(signal: &[f32]) -> bool {
    signal.iter().all(|sample| sample.is_finite())
}

/// How many samples are "denormal": so close to zero that some CPUs become very slow.
pub fn count_denormals(signal: &[f32]) -> usize {
    signal.iter().filter(|sample| sample.is_subnormal()).count()
}

/// The index of the sample with the largest absolute value. `None` if the signal is silent.
pub fn index_of_peak(signal: &[f32]) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (index, sample) in signal.iter().enumerate() {
        let level = sample.abs();
        if level > 0.0 && best.is_none_or(|(_, loudest)| level > loudest) {
            best = Some((index, level));
        }
    }
    best.map(|(index, _)| index)
}

/// Where two multi-channel signals differ the most.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Difference {
    pub channel: usize,
    pub frame: usize,
    /// The absolute difference at that position.
    pub amount: f32,
}

/// The largest difference between two multi-channel signals.
///
/// Returns an error when the shapes differ, because then no sample-by-sample comparison makes
/// sense.
pub fn max_difference(a: &[Vec<f32>], b: &[Vec<f32>]) -> Result<Difference, String> {
    if a.len() != b.len() {
        return Err(format!("{} channels versus {} channels", a.len(), b.len()));
    }
    let mut worst = Difference { channel: 0, frame: 0, amount: 0.0 };
    for (channel, (left, right)) in a.iter().zip(b).enumerate() {
        if left.len() != right.len() {
            return Err(format!(
                "channel {channel} has {} samples versus {} samples",
                left.len(),
                right.len()
            ));
        }
        for (frame, (x, y)) in left.iter().zip(right).enumerate() {
            // NaN must count as a difference, and as the worst one possible.
            let amount = (x - y).abs();
            let amount = if amount.is_nan() { f32::INFINITY } else { amount };
            if amount > worst.amount {
                worst = Difference { channel, frame, amount };
            }
        }
    }
    Ok(worst)
}

/// How strongly one frequency is present in a signal, as the amplitude of that sine component.
///
/// A sine of amplitude 0.5 at exactly `frequency_hz` measures 0.5.
pub fn amplitude_at(signal: &[f32], frequency_hz: f32, sample_rate: f32) -> f32 {
    if signal.is_empty() {
        return 0.0;
    }
    // One bin of a Fourier transform, with a Hann window so the result does not depend on
    // where in its cycle the sine happens to start and stop.
    let step = std::f64::consts::TAU * f64::from(frequency_hz) / f64::from(sample_rate);
    let window_step = std::f64::consts::TAU / signal.len() as f64;
    let (mut real, mut imaginary, mut window_sum) = (0.0_f64, 0.0_f64, 0.0_f64);
    for (index, sample) in signal.iter().enumerate() {
        let window = 0.5 - 0.5 * (window_step * index as f64).cos();
        let phase = step * index as f64;
        real += f64::from(*sample) * window * phase.cos();
        imaginary += f64::from(*sample) * window * phase.sin();
        window_sum += window;
    }
    (2.0 * (real * real + imaginary * imaginary).sqrt() / window_sum) as f32
}

/// How much a processor boosts or cuts one frequency, in decibels: one point of its frequency
/// response.
///
/// Plays a sine through the processor and compares input and output once things have settled.
/// Only meaningful for processors that behave linearly (filters, EQs, gains).
pub fn gain_db_at<P: Processor>(
    processor: &mut P,
    settings: &P::Settings,
    frequency_hz: f32,
    sample_rate: f32,
) -> f32 {
    let num_frames = sample_rate as usize; // one second
    let sine = dsp_kit::signals::sine(frequency_hz, 0.25, sample_rate, num_frames);
    let output =
        TestHost::new(sample_rate, 256).render(processor, settings, std::slice::from_ref(&sine));

    // Skip the first half: filters need a moment to settle.
    let settled = num_frames / 2..;
    let input_level = amplitude_at(&sine[settled.clone()], frequency_hz, sample_rate);
    let output_level = amplitude_at(&output.audio[0][settled], frequency_hz, sample_rate);
    gain_to_db(output_level / input_level)
}

/// By how many samples `output` lags behind `input`, found by sliding one over the other and
/// looking for the best match. Searches delays from `0` to `max_delay`.
///
/// Returns `None` when either signal is silent.
pub fn delay_between(input: &[f32], output: &[f32], max_delay: usize) -> Option<usize> {
    if peak(input) == 0.0 || peak(output) == 0.0 {
        return None;
    }
    let mut best: Option<(usize, f64)> = None;
    for delay in 0..=max_delay.min(output.len().saturating_sub(1)) {
        let similarity: f64 = input
            .iter()
            .zip(&output[delay..])
            .map(|(x, y)| f64::from(*x) * f64::from(*y))
            .sum::<f64>()
            .abs();
        if best.is_none_or(|(_, highest)| similarity > highest) {
            best = Some((delay, similarity));
        }
    }
    best.map(|(delay, _)| delay)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsp_kit::signals;

    #[test]
    fn levels_in_decibels() {
        let sine = signals::sine(1_000.0, 1.0, 48_000.0, 48_000);
        assert!((peak_db(&sine) - 0.0).abs() < 0.01);
        assert!((rms_db(&sine) + 3.01).abs() < 0.01);
        assert!(is_silent(&signals::silence(100), -80.0));
        assert!(!is_silent(&sine, -80.0));
    }

    #[test]
    fn finds_bad_numbers() {
        assert!(all_finite(&[0.0, 1.0, -1.0]));
        assert!(!all_finite(&[0.0, f32::NAN]));
        assert!(!all_finite(&[f32::INFINITY]));
        assert_eq!(count_denormals(&[0.0, 1.0e-40, 1.0, -1.0e-41]), 2);
    }

    #[test]
    fn finds_the_peak() {
        assert_eq!(index_of_peak(&[0.0, 0.2, -0.9, 0.5]), Some(2));
        assert_eq!(index_of_peak(&[0.0, 0.0]), None);
    }

    #[test]
    fn finds_the_largest_difference() {
        let a = vec![vec![0.0, 1.0, 2.0], vec![0.0, 0.0, 0.0]];
        let b = vec![vec![0.0, 1.0, 2.5], vec![0.0, -0.75, 0.0]];
        let difference = max_difference(&a, &b).unwrap();
        assert_eq!(difference, Difference { channel: 1, frame: 1, amount: 0.75 });

        assert!(max_difference(&a, &a[..1]).is_err());
        assert!(max_difference(&a, &[vec![0.0], vec![0.0]]).is_err());
    }

    #[test]
    fn nan_counts_as_a_difference() {
        let a = vec![vec![0.0, 0.0]];
        let b = vec![vec![0.0, f32::NAN]];
        assert_eq!(max_difference(&a, &b).unwrap().amount, f32::INFINITY);
    }

    #[test]
    fn measures_the_amplitude_of_one_frequency() {
        let sine = signals::sine(1_000.0, 0.5, 48_000.0, 48_000);
        assert!((amplitude_at(&sine, 1_000.0, 48_000.0) - 0.5).abs() < 1e-3);
        assert!(amplitude_at(&sine, 5_000.0, 48_000.0) < 1e-3);
    }

    #[test]
    fn finds_a_delay() {
        let input = signals::white_noise(3, 1.0, 2_000);
        let mut output = vec![0.0; 37];
        output.extend(input.iter().map(|sample| sample * -0.5));
        assert_eq!(delay_between(&input, &output, 100), Some(37));
        assert_eq!(delay_between(&input, &signals::silence(100), 100), None);
    }
}
