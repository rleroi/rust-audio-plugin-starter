//! Spectrum analysis: which frequencies a signal is made of.
//!
//! Needs the `fft` feature of this crate.

use crate::Scope;
use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// Turns the latest samples of a [`Scope`] into a spectrum for a display.
///
/// **For the GUI thread.** An FFT is too much work to do casually on the audio thread, and
/// a display only needs a new spectrum some 60 times per second. So the audio thread just
/// writes samples into a `Scope`, and the editor does the analysis when it draws:
///
/// ```
/// use dsp_kit::Scope;
/// use dsp_kit::spectrum::SpectrumAnalyzer;
///
/// let scope = Scope::new(2048);
/// for n in 0..2048 {
///     // A sine wave at 3 kHz with an amplitude of 0.5, sampled at 48 kHz.
///     scope.write(0.5 * (std::f32::consts::TAU * 3_000.0 * n as f32 / 48_000.0).sin());
/// }
///
/// let mut analyzer = SpectrumAnalyzer::new(2048); // allocates: create it once
/// let levels_db = analyzer.analyze(&scope, 1.0 / 60.0);
///
/// // The loudest bin is the one at 3 kHz, and it shows the level of the sine: -6 dB.
/// let loudest = (0..levels_db.len()).max_by(|a, b| levels_db[*a].total_cmp(&levels_db[*b]));
/// assert_eq!(loudest, Some(128));
/// assert_eq!(SpectrumAnalyzer::bin_hz(128, 2048, 48_000.0), 3_000.0);
/// assert!((levels_db[128] + 6.0).abs() < 0.1);
/// ```
pub struct SpectrumAnalyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    /// The bell-shaped curve the samples are faded in and out with before the analysis.
    window: Vec<f32>,
    samples: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// What is shown: the level of each bin in dB, with falling levels slowed down.
    levels_db: Vec<f32>,
    /// How fast a level may fall, in dB per second.
    fall_db_per_second: f32,
    /// How many samples the scope had seen at the last analysis.
    seen: usize,
}

impl SpectrumAnalyzer {
    /// The level that stands for "nothing", in dB.
    pub const FLOOR_DB: f32 = -120.0;

    /// An analyzer that looks at `size` samples at a time; `size` is rounded up to a power
    /// of two. More samples tell frequencies apart better (important for the bass) but
    /// react slower. 2048 or 4096 are good for a display. Allocates.
    pub fn new(size: usize) -> Self {
        let size = size.max(16).next_power_of_two();
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(size);
        // A Hann window. Without it, the abrupt start and end of the stretch of samples
        // would show up as frequencies that are not in the signal.
        let window = (0..size)
            .map(|n| 0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / size as f32).cos())
            .collect();
        Self {
            window,
            samples: fft.make_input_vec(),
            spectrum: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            levels_db: vec![Self::FLOOR_DB; size / 2 + 1],
            fall_db_per_second: 36.0,
            seen: 0,
            fft,
        }
    }

    /// How fast the display falls back after a sound has stopped, in dB per second.
    /// Slower is calmer to look at. Rising is always immediate.
    pub fn fall_speed(mut self, db_per_second: f32) -> Self {
        self.set_fall_speed(db_per_second);
        self
    }

    /// Change the [`fall_speed`](Self::fall_speed) of an analyzer that is in use.
    pub fn set_fall_speed(&mut self, db_per_second: f32) {
        self.fall_db_per_second = db_per_second.max(0.0);
    }

    /// How many samples are analyzed at a time.
    pub fn size(&self) -> usize {
        self.window.len()
    }

    /// The frequency in Hz that bin number `bin` stands for, for an analyzer of `size`
    /// samples.
    pub fn bin_hz(bin: usize, size: usize, sample_rate: f32) -> f32 {
        bin as f32 * sample_rate / size.max(1) as f32
    }

    /// Analyze the latest samples in `scope`. Returns the level of each frequency bin in dB,
    /// where `0.0` is a sine wave at full scale: `size() / 2 + 1` bins, from 0 Hz to half
    /// the sample rate.
    ///
    /// `seconds_since_last` is the time since the previous call (the frame time of your
    /// editor): it sets how far the levels may have fallen.
    pub fn analyze(&mut self, scope: &Scope, seconds_since_last: f32) -> &[f32] {
        let written = scope.read_latest(&mut self.samples);
        let fall = self.fall_db_per_second * seconds_since_last.max(0.0);

        if written == self.seen {
            // No new audio (the host stopped, or the plugin is not processing): fall silent.
            for level in &mut self.levels_db {
                *level = (*level - fall).max(Self::FLOOR_DB);
            }
            return &self.levels_db;
        }
        self.seen = written;

        for (sample, window) in self.samples.iter_mut().zip(&self.window) {
            *sample *= window;
        }
        let result =
            self.fft.process_with_scratch(&mut self.samples, &mut self.spectrum, &mut self.scratch);
        if result.is_err() {
            // Cannot happen: all buffers were made by the FFT itself. Show nothing new.
            return &self.levels_db;
        }

        // So that a sine wave at full scale reads as 0 dB: an FFT adds up `size` samples,
        // half of the level goes to the mirror image of each frequency, and the window
        // takes away half on average.
        let scale = 4.0 / self.window.len() as f32;
        for (level, bin) in self.levels_db.iter_mut().zip(&self.spectrum) {
            let now = (20.0 * (bin.norm() * scale).max(1.0e-6).log10()).max(Self::FLOOR_DB);
            *level = now.max(*level - fall);
        }
        &self.levels_db
    }

    /// The levels of the last [`analyze`](Self::analyze), without analyzing again.
    pub fn levels_db(&self) -> &[f32] {
        &self.levels_db
    }
}

impl std::fmt::Debug for SpectrumAnalyzer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpectrumAnalyzer").field("size", &self.size()).finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals;

    const SAMPLE_RATE: f32 = 48_000.0;

    fn scope_with(signal: &[f32]) -> Scope {
        let scope = Scope::new(signal.len());
        for sample in signal {
            scope.write(*sample);
        }
        scope
    }

    #[test]
    fn a_sine_shows_up_at_its_frequency_and_level() {
        let scope = scope_with(&signals::sine(1_500.0, 0.25, SAMPLE_RATE, 4096));
        let mut analyzer = SpectrumAnalyzer::new(4096);
        let levels = analyzer.analyze(&scope, 0.0).to_vec();
        assert_eq!(levels.len(), 2049);

        let loudest = (0..levels.len()).max_by(|a, b| levels[*a].total_cmp(&levels[*b]));
        assert_eq!(loudest, Some(128), "1.5 kHz is bin 128 of 4096 at 48 kHz");
        assert_eq!(SpectrumAnalyzer::bin_hz(128, 4096, SAMPLE_RATE), 1_500.0);
        assert!(
            (levels[128] + 12.04).abs() < 0.1,
            "an amplitude of 0.25 is -12 dB: {}",
            levels[128]
        );
        assert!(levels[1024] < -90.0, "far away from the sine it is quiet: {}", levels[1024]);
    }

    #[test]
    fn silence_reads_as_the_floor() {
        let scope = scope_with(&[0.0; 1024]);
        let mut analyzer = SpectrumAnalyzer::new(1024);
        assert!(
            analyzer.analyze(&scope, 0.0).iter().all(|level| *level == SpectrumAnalyzer::FLOOR_DB)
        );
    }

    #[test]
    fn levels_rise_at_once_and_fall_slowly() {
        let scope = Scope::new(1024);
        let mut analyzer = SpectrumAnalyzer::new(1024).fall_speed(20.0);
        let loud = signals::sine(3_000.0, 1.0, SAMPLE_RATE, 1024);
        for sample in &loud {
            scope.write(*sample);
        }
        let risen = analyzer.analyze(&scope, 1.0 / 60.0)[64];
        assert!(risen.abs() < 0.1, "there at once: {risen}");

        // Then silence: half a second later the level has fallen by 10 dB, not to the floor.
        for _ in 0..1024 {
            scope.write(0.0);
        }
        let fallen = analyzer.analyze(&scope, 0.5)[64];
        assert!((fallen - (risen - 10.0)).abs() < 0.01, "{fallen}");
        assert_eq!(analyzer.levels_db()[64], fallen);
    }

    #[test]
    fn without_new_audio_the_display_falls_silent() {
        let scope = scope_with(&signals::sine(3_000.0, 1.0, SAMPLE_RATE, 1024));
        let mut analyzer = SpectrumAnalyzer::new(1024).fall_speed(20.0);
        analyzer.analyze(&scope, 0.0);
        // The same recording again: nothing was written in between.
        let level = analyzer.analyze(&scope, 1.0)[64];
        assert!((level + 20.0).abs() < 0.1, "{level}");
        let level = analyzer.analyze(&scope, 100.0)[64];
        assert_eq!(level, SpectrumAnalyzer::FLOOR_DB);
    }

    #[test]
    fn odd_sizes_are_rounded_up() {
        assert_eq!(SpectrumAnalyzer::new(1000).size(), 1024);
        assert_eq!(SpectrumAnalyzer::new(0).size(), 16);
    }
}
