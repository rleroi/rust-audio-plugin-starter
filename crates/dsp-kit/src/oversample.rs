//! Oversampling: run a part of your DSP at a multiple of the sample rate.
//!
//! Anything that bends a waveform (saturation, clipping, folding) creates new, higher
//! frequencies. Digital audio cannot hold frequencies above half the sample rate, and those
//! that land there do not disappear: they fold back down as tones that have nothing to do
//! with the music ("aliasing"), heard as a harsh, gritty layer.
//!
//! The cure: raise the sample rate for the part that bends, so the new frequencies have room,
//! then filter them away and come back down. That is what an [`Oversampler`] does.

use crate::DelayLine;

/// How many times the sample rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Oversampling {
    /// No oversampling, and no extra CPU.
    #[default]
    Off,
    /// Twice the sample rate.
    X2,
    /// Four times the sample rate: cleaner still, for about twice the work of `X2`.
    X4,
}

impl Oversampling {
    /// `1`, `2` or `4`.
    pub const fn factor(self) -> usize {
        match self {
            Oversampling::Off => 1,
            Oversampling::X2 => 2,
            Oversampling::X4 => 4,
        }
    }
}

/// Half the size of the filter between the normal rate and twice that: it has `4 * 16 - 1`
/// taps, and is flat up to about 18.5 kHz at a sample rate of 44.1 kHz.
const OUTER_HALF: usize = 16;
/// The same for the filter between twice and four times the rate. It has far more room to
/// work in, so it can be much shorter.
const INNER_HALF: usize = 8;
/// How well the filters remove what must not get through, in dB.
const ATTENUATION_DB: f64 = 80.0;

/// Runs a function at 2 or 4 times the sample rate.
///
/// ```
/// use dsp_kit::oversample::{Oversampler, Oversampling};
/// use dsp_kit::shapers;
///
/// let mut oversampler = Oversampler::new();
/// oversampler.prepare(2); // in `prepare`: allocates. Two channels.
/// oversampler.set(Oversampling::X4);
///
/// let mut left = [0.5_f32; 64];
/// let drive = 4.0;
/// // The closure is called four times for every sample in `left`.
/// oversampler.process(0, &mut left, |sample| shapers::tanh(sample * drive));
///
/// // Filtering takes time: tell the host how much, in `latency_samples` of your processor.
/// assert_eq!(Oversampler::LATENCY, 39);
/// ```
///
/// Inside the closure the sample rate is `factor()` times higher. Filters and other things
/// that count in samples must be set up for that rate if you use them in there.
///
/// ## The latency is always the same
///
/// The filters delay the signal: by 31 samples at 2x, by 39 at 4x. A latency that changes
/// while the music plays is trouble: the host has to stop, realign every track and start
/// again, and not every host gets that right. So the output is held back a little more where
/// needed, and is exactly [`LATENCY`](Self::LATENCY) samples late at *every* setting, also
/// with oversampling off. Report that number once and forget about it.
#[derive(Debug, Clone, Default)]
pub struct Oversampler {
    setting: Oversampling,
    /// The filter between the normal rate and twice that.
    outer_taps: Vec<f32>,
    /// The filter between twice and four times the rate.
    inner_taps: Vec<f32>,
    channels: Vec<Channel>,
}

impl Oversampler {
    /// How many samples the output is late, at every setting. Return this from
    /// `latency_samples` of your processor, and give it to a
    /// [`DryWet`](crate::mix::DryWet) so the dry signal waits as long.
    pub const LATENCY: usize = 2 * OUTER_HALF - 1 + INNER_HALF;

    /// Does nothing until [`prepare`](Self::prepare) is called.
    pub const fn new() -> Self {
        Self {
            setting: Oversampling::Off,
            outer_taps: Vec::new(),
            inner_taps: Vec::new(),
            channels: Vec::new(),
        }
    }

    /// Design the filters and make room for `num_channels` channels. Allocates: call it from
    /// `prepare`. The filters do not depend on the sample rate.
    pub fn prepare(&mut self, num_channels: usize) {
        self.outer_taps = half_band_taps(OUTER_HALF);
        self.inner_taps = half_band_taps(INNER_HALF);
        self.channels.clear();
        self.channels.resize_with(num_channels, Channel::new);
    }

    /// Choose the amount of oversampling. Does not allocate, so it is fine to call for
    /// every block. A change clears the filters, which can click: treat it as a setting,
    /// not as something to automate.
    pub fn set(&mut self, setting: Oversampling) {
        if setting != self.setting {
            self.setting = setting;
            self.reset();
        }
    }

    pub fn setting(&self) -> Oversampling {
        self.setting
    }

    /// How many times the closure of [`process`](Self::process) runs per sample.
    pub fn factor(&self) -> usize {
        self.setting.factor()
    }

    /// Forget the past. Does not allocate.
    pub fn reset(&mut self) {
        for channel in &mut self.channels {
            channel.clear();
        }
    }

    /// How many samples the output is late: [`LATENCY`](Self::LATENCY), whatever the setting.
    pub fn latency_samples(&self) -> u32 {
        Self::LATENCY as u32
    }

    /// How many samples the filters of the current setting delay the signal by themselves.
    fn filter_delay(&self) -> usize {
        match self.setting {
            Oversampling::Off => 0,
            Oversampling::X2 => 2 * OUTER_HALF - 1,
            Oversampling::X4 => 2 * OUTER_HALF - 1 + INNER_HALF,
        }
    }

    /// Process the samples of one channel: `shape` is called [`factor`](Self::factor) times
    /// per sample, with the oversampled signal.
    pub fn process(
        &mut self,
        channel: usize,
        samples: &mut [f32],
        mut shape: impl FnMut(f32) -> f32,
    ) {
        // What is missing to make the latency the same at every setting.
        let padding = Self::LATENCY - self.filter_delay();
        let (outer_taps, inner_taps) = (&self.outer_taps, &self.inner_taps);
        let Some(channel) = self.channels.get_mut(channel) else {
            // Not prepared for this channel: all that can be done is to run the function.
            for sample in samples {
                *sample = shape(*sample);
            }
            return;
        };

        match self.setting {
            Oversampling::Off => {
                for sample in samples.iter_mut() {
                    *sample = shape(*sample);
                }
            }
            Oversampling::X2 => {
                for sample in samples.iter_mut() {
                    let (first, second) = channel.outer.up(outer_taps, *sample);
                    *sample = channel.outer.down(outer_taps, shape(first), shape(second));
                }
            }
            Oversampling::X4 => {
                for sample in samples.iter_mut() {
                    let (first, second) = channel.outer.up(outer_taps, *sample);
                    let mut shaped = [0.0; 2];
                    for (shaped, at_twice_the_rate) in shaped.iter_mut().zip([first, second]) {
                        let (first, second) = channel.inner.up(inner_taps, at_twice_the_rate);
                        let output = channel.inner.down(inner_taps, shape(first), shape(second));
                        // The inner filters delay by an odd number of samples at twice the
                        // rate, which would be half a sample at the normal rate. One more
                        // sample of delay here makes the latency a whole number.
                        *shaped = std::mem::replace(&mut channel.held, output);
                    }
                    *sample = channel.outer.down(outer_taps, shaped[0], shaped[1]);
                }
            }
        }

        if padding > 0 {
            for sample in samples.iter_mut() {
                let delayed = channel.padding.read(padding);
                channel.padding.write(*sample);
                *sample = delayed;
            }
        }
    }
}

/// The filter memory of one channel.
#[derive(Debug, Clone)]
struct Channel {
    outer: Stage,
    inner: Stage,
    /// The one-sample delay between the inner and the outer stage.
    held: f32,
    /// Holds the output back where the filters are quicker than [`Oversampler::LATENCY`].
    padding: DelayLine,
}

impl Channel {
    fn new() -> Self {
        let mut padding = DelayLine::new();
        padding.set_max_delay(Oversampler::LATENCY);
        Self { outer: Stage::new(OUTER_HALF), inner: Stage::new(INNER_HALF), held: 0.0, padding }
    }

    fn clear(&mut self) {
        self.outer.clear();
        self.inner.clear();
        self.held = 0.0;
        self.padding.clear();
    }
}

/// One doubling of the sample rate and the halving that undoes it.
///
/// Both use the same "half-band" low-pass filter, which lets through the lower half of the
/// spectrum. Every second tap of such a filter is zero, except the middle one, which is one
/// half. That makes it cheap: of its `4 * half - 1` taps, only `2 * half` need a
/// multiplication.
#[derive(Debug, Clone)]
struct Stage {
    half: usize,
    /// The latest samples that went up.
    up: History,
    /// The latest samples that came back down: the 1st, 3rd, 5th... and the 2nd, 4th, 6th...
    even: History,
    odd: History,
}

impl Stage {
    fn new(half: usize) -> Self {
        Self {
            half,
            up: History::new(2 * half),
            even: History::new(2 * half),
            odd: History::new(half + 1),
        }
    }

    fn clear(&mut self) {
        self.up.clear();
        self.even.clear();
        self.odd.clear();
    }

    /// One sample in, two samples out at twice the rate.
    #[inline]
    fn up(&mut self, taps: &[f32], sample: f32) -> (f32, f32) {
        self.up.push(sample);
        // Doubling the rate means putting a zero after every sample and filtering the
        // result. Half of the multiplications would be with those zeros, so they are
        // skipped: the first output needs the taps, the second is just an older input.
        let filtered: f32 = taps.iter().enumerate().map(|(n, tap)| tap * self.up.ago(n)).sum();
        (2.0 * filtered, self.up.ago(self.half - 1))
    }

    /// Two samples in at twice the rate, one sample out.
    #[inline]
    fn down(&mut self, taps: &[f32], first: f32, second: f32) -> f32 {
        self.even.push(first);
        self.odd.push(second);
        // Filter, then keep every second sample. Only the kept ones are calculated.
        let filtered: f32 = taps.iter().enumerate().map(|(n, tap)| tap * self.even.ago(n)).sum();
        filtered + 0.5 * self.odd.ago(self.half)
    }
}

/// The last few samples of a signal.
#[derive(Debug, Clone)]
struct History {
    buffer: Vec<f32>,
    /// Where the latest sample is.
    position: usize,
    /// Buffer length minus one. The length is a power of two, so `index & mask` wraps around.
    mask: usize,
}

impl History {
    fn new(length: usize) -> Self {
        let length = length.max(1).next_power_of_two();
        Self { buffer: vec![0.0; length], position: 0, mask: length - 1 }
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
    }

    #[inline]
    fn push(&mut self, sample: f32) {
        self.position = (self.position + 1) & self.mask;
        self.buffer[self.position] = sample;
    }

    /// The sample pushed `count` pushes before the latest one.
    #[inline]
    fn ago(&self, count: usize) -> f32 {
        self.buffer[self.position.wrapping_sub(count) & self.mask]
    }
}

/// The taps of a half-band low-pass filter that need a multiplication: those at the even
/// positions of a filter with `4 * half - 1` taps.
///
/// Designed the classic way: the ideal filter (a `sin(x) / x` curve, endlessly long) cut to
/// length with a Kaiser window, which trades the steepness of the filter against how much
/// it lets through of what it should stop.
fn half_band_taps(half: usize) -> Vec<f32> {
    let length = 4 * half - 1;
    let center = (2 * half - 1) as f64;
    let beta = 0.1102 * (ATTENUATION_DB - 8.7);

    let taps: Vec<f64> = (0..2 * half)
        .map(|n| {
            let distance = (2 * n) as f64 - center;
            let x = std::f64::consts::PI * distance / 2.0;
            let ideal = 0.5 * x.sin() / x; // never 0 / 0: the distance is odd
            let across = distance / ((length - 1) as f64 / 2.0);
            let window =
                bessel_i0(beta * (1.0 - across * across).max(0.0).sqrt()) / bessel_i0(beta);
            ideal * window
        })
        .collect();

    // Together with the middle tap of one half, the taps must add up to exactly one, or
    // the volume would change.
    let sum: f64 = taps.iter().sum();
    taps.iter().map(|tap| (tap * 0.5 / sum) as f32).collect()
}

/// The modified Bessel function of the first kind, order zero: the curve that the Kaiser
/// window is made of.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    for k in 1..60 {
        term *= (x / (2.0 * k as f64)).powi(2);
        sum += term;
        if term < sum * 1.0e-17 {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{shapers, signals};
    use test_kit::measure::{amplitude_at, index_of_peak};

    const SAMPLE_RATE: f32 = 48_000.0;
    const SETTINGS: [Oversampling; 3] = [Oversampling::Off, Oversampling::X2, Oversampling::X4];

    fn prepared(setting: Oversampling) -> Oversampler {
        let mut oversampler = Oversampler::new();
        oversampler.prepare(1);
        oversampler.set(setting);
        oversampler
    }

    fn decibels(amplitude: f32) -> f32 {
        20.0 * amplitude.max(1.0e-12).log10()
    }

    #[test]
    fn the_latency_is_the_same_at_every_setting() {
        for setting in SETTINGS {
            let mut oversampler = prepared(setting);
            let mut impulse = signals::impulse(256);
            oversampler.process(0, &mut impulse, |sample| sample);
            assert_eq!(index_of_peak(&impulse), Some(Oversampler::LATENCY), "{setting:?}");
            assert_eq!(oversampler.latency_samples() as usize, Oversampler::LATENCY);
        }
        assert_eq!(Oversampler::LATENCY, 39);
    }

    #[test]
    fn doing_nothing_at_the_higher_rate_changes_nothing_but_the_timing() {
        for setting in SETTINGS {
            let mut oversampler = prepared(setting);
            let input = signals::sine(1_000.0, 0.8, SAMPLE_RATE, 4_800);
            let mut output = input.clone();
            oversampler.process(0, &mut output, |sample| sample);

            let largest_difference = (200..4_800)
                .map(|n| (output[n] - input[n - Oversampler::LATENCY]).abs())
                .fold(0.0, f32::max);
            assert!(largest_difference < 1.0e-3, "{setting:?}: off by {largest_difference}");
        }
    }

    #[test]
    fn the_treble_survives() {
        for setting in [Oversampling::X2, Oversampling::X4] {
            let mut oversampler = prepared(setting);
            let mut signal = signals::sine(16_000.0, 0.5, SAMPLE_RATE, 9_600);
            oversampler.process(0, &mut signal, |sample| sample);
            let change = decibels(amplitude_at(&signal[1_000..], 16_000.0, SAMPLE_RATE) / 0.5);
            assert!(change.abs() < 0.1, "{setting:?}: 16 kHz changed by {change} dB");
        }
    }

    /// A 7 kHz tone, saturated. Its fifth harmonic is at 35 kHz, which a sample rate of
    /// 48 kHz cannot hold: without oversampling it comes back as a tone at 13 kHz.
    fn alias_db(setting: Oversampling) -> f32 {
        let mut oversampler = prepared(setting);
        let mut signal = signals::sine(7_000.0, 1.0, SAMPLE_RATE, 48_000);
        oversampler.process(0, &mut signal, |sample| shapers::tanh(sample * 4.0));
        decibels(amplitude_at(&signal[1_000..], 13_000.0, SAMPLE_RATE))
    }

    #[test]
    fn oversampling_removes_aliasing() {
        let (off, twice, four_times) =
            (alias_db(Oversampling::Off), alias_db(Oversampling::X2), alias_db(Oversampling::X4));
        assert!(off > -25.0, "without oversampling the false tone is loud: {off} dB");
        assert!(twice < off - 40.0, "2x: {twice} dB, against {off} dB without");
        assert!(four_times < off - 60.0, "4x: {four_times} dB, against {off} dB without");
    }

    #[test]
    fn the_closure_runs_once_per_oversampled_sample() {
        for setting in SETTINGS {
            let mut oversampler = prepared(setting);
            let mut calls = 0;
            oversampler.process(0, &mut [0.0; 100], |sample| {
                calls += 1;
                sample
            });
            assert_eq!(calls, 100 * setting.factor(), "{setting:?}");
            assert_eq!(oversampler.factor(), setting.factor());
        }
    }

    #[test]
    fn reset_and_a_change_of_setting_clear_the_filters() {
        let mut oversampler = prepared(Oversampling::X4);
        oversampler.process(0, &mut [1.0; 64], |sample| sample);
        oversampler.reset();
        let mut silence = [0.0; 64];
        oversampler.process(0, &mut silence, |sample| sample);
        assert!(silence.iter().all(|sample| *sample == 0.0));

        oversampler.process(0, &mut [1.0; 64], |sample| sample);
        oversampler.set(Oversampling::X2);
        oversampler.set(Oversampling::X4);
        oversampler.process(0, &mut silence, |sample| sample);
        assert!(silence.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn unprepared_or_for_an_unknown_channel_it_only_runs_the_closure() {
        let mut oversampler = Oversampler::new();
        oversampler.set(Oversampling::X4);
        let mut samples = [1.0, 2.0];
        oversampler.process(0, &mut samples, |sample| sample * 2.0);
        assert_eq!(samples, [2.0, 4.0]);

        let mut oversampler = prepared(Oversampling::X2);
        oversampler.process(7, &mut samples, |sample| sample * 2.0);
        assert_eq!(samples, [4.0, 8.0], "not even delayed: there is no memory for this channel");
    }

    #[test]
    fn the_filters_pass_a_constant_unchanged() {
        for half in [OUTER_HALF, INNER_HALF] {
            let taps = half_band_taps(half);
            assert_eq!(taps.len(), 2 * half);
            let sum: f32 = taps.iter().sum();
            assert!((sum - 0.5).abs() < 1.0e-6);
            // Symmetric: the same forwards and backwards.
            for n in 0..half {
                assert!((taps[n] - taps[2 * half - 1 - n]).abs() < 1.0e-7);
            }
        }
    }
}
