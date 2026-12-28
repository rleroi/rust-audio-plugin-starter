//! A linear-phase filter with any frequency response you like.

use crate::{ProcessSpec, num_frames};
use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// A filter that makes each frequency as loud as you say, and delays all of them by the
/// same time: **linear phase**. What mastering equalizers offer as their "linear phase"
/// mode. Needs the `fft` feature of this crate.
///
/// You describe the filter by its curve: a function from frequency to gain.
///
/// ```
/// use dsp_kit::ProcessSpec;
/// use dsp_kit::filters::LinearPhaseFilter;
///
/// let mut filter = LinearPhaseFilter::new();
/// filter.prepare(ProcessSpec::new(48_000.0, 512, 2)); // allocates
/// // Everything above 1 kHz at half the level.
/// filter.set_response(|hz| if hz > 1_000.0 { 0.5 } else { 1.0 });
///
/// // Tell the host: the output is late by this much.
/// assert_eq!(filter.latency_samples(), 3072);
/// ```
///
/// ## What it costs
///
/// - **Latency**: 64 ms at 48 kHz (and about as long at other sample rates). It is fixed,
///   and the host makes up for it once you report it. Useless for playing live.
/// - **Pre-ringing**: a filter that shifts nothing in time has to spread its ringing to
///   *both* sides of a sound. A steep or narrow curve makes a faint swell *before* a drum
///   hit. An ordinary filter only rings after it.
/// - **Coarse in the bass**: the curve is only followed in steps of about 12 Hz. A narrow
///   bell at 40 Hz comes out wider and shallower than drawn.
/// - **CPU**: a few FFTs per 1024 samples. More than a biquad, still small.
///
/// ## How it works
///
/// The curve is turned into the taps of a long FIR filter (see [`Fir`](super::Fir)), 4096
/// of them at 48 kHz. Summing 4096 products for every sample would be slow, so the audio
/// is filtered a block at a time with FFTs, which gives the very same result much cheaper.
/// When the curve changes, one block is filtered both ways and faded from old to new.
pub struct LinearPhaseFilter {
    /// The taps span this many samples: the frequency resolution.
    design_size: usize,
    /// The FFT size for filtering.
    fft_size: usize,
    /// How many samples are filtered at a time.
    hop: usize,
    sample_rate: f32,

    design_inverse: Option<Arc<dyn ComplexToReal<f32>>>,
    forward: Option<Arc<dyn RealToComplex<f32>>>,
    inverse: Option<Arc<dyn ComplexToReal<f32>>>,

    /// The curve that was asked for, one gain per design bin, until it is in use.
    wanted: Vec<f32>,
    has_wanted: bool,
    /// The filter in use, and the one that is being faded to: as spectra.
    kernel: Vec<Complex<f32>>,
    next_kernel: Vec<Complex<f32>>,

    channels: Vec<Channel>,
    /// How many samples of the current hop have come in.
    filled: usize,
    /// Has a hop been filtered since the last reset?
    running: bool,

    // Scratch space.
    design_spectrum: Vec<Complex<f32>>,
    design_time: Vec<f32>,
    time: Vec<f32>,
    spectrum: Vec<Complex<f32>>,
    product: Vec<Complex<f32>>,
    faded: Vec<f32>,
    scratch: Vec<Complex<f32>>,
}

/// What is remembered per channel.
#[derive(Debug, Clone, Default)]
struct Channel {
    /// The latest `fft_size` input samples.
    history: Vec<f32>,
    /// The input of the hop that is coming in.
    incoming: Vec<f32>,
    /// The output of the hop before, on its way out.
    outgoing: Vec<f32>,
}

impl std::fmt::Debug for LinearPhaseFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinearPhaseFilter")
            .field("design_size", &self.design_size)
            .field("hop", &self.hop)
            .field("channels", &self.channels.len())
            .finish_non_exhaustive()
    }
}

impl Default for LinearPhaseFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl LinearPhaseFilter {
    /// A filter that is not ready yet: call [`prepare`](Self::prepare).
    pub fn new() -> Self {
        Self {
            design_size: 0,
            fft_size: 0,
            hop: 0,
            sample_rate: 48_000.0,
            design_inverse: None,
            forward: None,
            inverse: None,
            wanted: Vec::new(),
            has_wanted: false,
            kernel: Vec::new(),
            next_kernel: Vec::new(),
            channels: Vec::new(),
            filled: 0,
            running: false,
            design_spectrum: Vec::new(),
            design_time: Vec::new(),
            time: Vec::new(),
            spectrum: Vec::new(),
            product: Vec::new(),
            faded: Vec::new(),
            scratch: Vec::new(),
        }
    }

    /// Get ready for this sample rate and number of channels. Allocates. Afterwards the
    /// filter changes nothing, until [`set_response`](Self::set_response).
    pub fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        // About 85 ms of taps at any sample rate, so the curve is followed equally well.
        self.design_size = match spec.sample_rate {
            rate if rate <= 50_000.0 => 4096,
            rate if rate <= 100_000.0 => 8192,
            _ => 16_384,
        };
        self.fft_size = self.design_size * 2;
        self.hop = self.design_size / 4;

        let mut planner = RealFftPlanner::<f32>::new();
        let design_inverse = planner.plan_fft_inverse(self.design_size);
        let forward = planner.plan_fft_forward(self.fft_size);
        let inverse = planner.plan_fft_inverse(self.fft_size);

        self.design_spectrum = design_inverse.make_input_vec();
        self.design_time = design_inverse.make_output_vec();
        self.time = forward.make_input_vec();
        self.spectrum = forward.make_output_vec();
        self.product = forward.make_output_vec();
        self.kernel = forward.make_output_vec();
        self.next_kernel = forward.make_output_vec();
        self.faded = vec![0.0; self.hop];
        let scratch = design_inverse
            .get_scratch_len()
            .max(forward.get_scratch_len())
            .max(inverse.get_scratch_len());
        self.scratch = vec![Complex::default(); scratch];
        self.wanted = vec![1.0; self.design_size / 2 + 1];

        self.design_inverse = Some(design_inverse);
        self.forward = Some(forward);
        self.inverse = Some(inverse);

        self.channels = vec![
            Channel {
                history: vec![0.0; self.fft_size],
                incoming: vec![0.0; self.hop],
                outgoing: vec![0.0; self.hop],
            };
            spec.num_channels
        ];

        // Start as a filter that changes nothing.
        self.design_kernel();
        std::mem::swap(&mut self.kernel, &mut self.next_kernel);
        self.has_wanted = false;
        self.reset();
    }

    /// Forget the past. The curve stays.
    pub fn reset(&mut self) {
        for channel in &mut self.channels {
            channel.history.fill(0.0);
            channel.incoming.fill(0.0);
            channel.outgoing.fill(0.0);
        }
        self.filled = 0;
        self.running = false;
    }

    /// For how many samples a sound can ring on in the output after it has ended in the
    /// input: the latency, and the ringing after it. For
    /// [`Processor::tail`](crate::Processor::tail).
    pub fn tail_samples(&self) -> u32 {
        (self.hop + self.fft_size) as u32
    }

    /// By how many samples the output is late. Fixed once [`prepare`](Self::prepare) has
    /// run: it does not depend on the curve.
    pub fn latency_samples(&self) -> u32 {
        (self.hop + self.design_size / 2) as u32
    }

    /// The curve the filter should have: `gain_at(frequency in Hz)` is the factor by which
    /// that frequency gets louder (above 1) or quieter (below 1).
    ///
    /// Call this when the curve has changed, not for every block: it asks `gain_at` about
    /// two thousand frequencies. The change is heard from the next block of 1024 samples on,
    /// faded in over that block. Does not allocate.
    pub fn set_response(&mut self, gain_at: impl Fn(f32) -> f32) {
        let bin_hz = self.sample_rate / self.design_size.max(1) as f32;
        for (bin, gain) in self.wanted.iter_mut().enumerate() {
            let asked = gain_at(bin as f32 * bin_hz);
            // A curve that is not a number anywhere must not poison the whole filter.
            *gain = if asked.is_finite() { asked.clamp(0.0, 1_000.0) } else { 1.0 };
        }
        self.has_wanted = true;
    }

    /// Filter one block of audio in place. The output is late by
    /// [`latency_samples`](Self::latency_samples).
    pub fn process(&mut self, audio: &mut [&mut [f32]]) {
        if self.hop == 0 {
            return;
        }
        for frame in 0..num_frames(audio) {
            for (channel, state) in audio.iter_mut().zip(&mut self.channels) {
                state.incoming[self.filled] = channel[frame];
                channel[frame] = state.outgoing[self.filled];
            }
            self.filled += 1;
            if self.filled == self.hop {
                self.filter_hop();
                self.filled = 0;
            }
        }
    }

    /// A hop of input is complete: filter it.
    fn filter_hop(&mut self) {
        let changing = self.has_wanted;
        if changing {
            self.design_kernel();
            self.has_wanted = false;
            // Nothing has been heard yet: no need to fade from a filter nobody asked for.
            if !self.running {
                std::mem::swap(&mut self.kernel, &mut self.next_kernel);
            }
        }
        let fading = changing && self.running;
        self.running = true;

        let (Some(forward), Some(inverse)) = (self.forward.clone(), self.inverse.clone()) else {
            return;
        };
        let (fft_size, hop) = (self.fft_size, self.hop);
        let scale = 1.0 / fft_size as f32;

        for state in &mut self.channels {
            // The newest hop joins the history, the oldest leaves.
            state.history.copy_within(hop.., 0);
            state.history[fft_size - hop..].copy_from_slice(&state.incoming);

            self.time.copy_from_slice(&state.history);
            let _ =
                forward.process_with_scratch(&mut self.time, &mut self.spectrum, &mut self.scratch);

            // Multiplying two spectra is the same as running the samples through the taps.
            // Only the last `hop` samples of the result are right, and those are the ones
            // that are new.
            let mut filter = |kernel: &[Complex<f32>], output: &mut [f32]| {
                for ((product, input), tap) in
                    self.product.iter_mut().zip(&self.spectrum).zip(kernel)
                {
                    *product = input * tap;
                }
                let _ = inverse.process_with_scratch(
                    &mut self.product,
                    &mut self.time,
                    &mut self.scratch,
                );
                for (out, sample) in output.iter_mut().zip(&self.time[fft_size - hop..]) {
                    *out = sample * scale;
                }
            };

            filter(&self.kernel, &mut state.outgoing);
            if fading {
                filter(&self.next_kernel, &mut self.faded);
                for (index, (old, new)) in state.outgoing.iter_mut().zip(&self.faded).enumerate() {
                    let amount = (index + 1) as f32 / hop as f32;
                    *old += (new - *old) * amount;
                }
            }
        }

        if fading {
            std::mem::swap(&mut self.kernel, &mut self.next_kernel);
        }
    }

    /// Turn the wanted curve into taps, and those into the spectrum that
    /// [`filter_hop`](Self::filter_hop) multiplies with: into `next_kernel`.
    fn design_kernel(&mut self) {
        let (Some(design_inverse), Some(forward)) =
            (self.design_inverse.clone(), self.forward.clone())
        else {
            return;
        };
        let size = self.design_size;

        // A spectrum of plain gains, without any shift in time, is the spectrum of taps
        // that are symmetric around time zero.
        for (bin, gain) in self.design_spectrum.iter_mut().zip(&self.wanted) {
            *bin = Complex::new(*gain, 0.0);
        }
        let _ = design_inverse.process_with_scratch(
            &mut self.design_spectrum,
            &mut self.design_time,
            &mut self.scratch,
        );

        // "Around time zero" means half of the taps are in the past. Move them all to the
        // right by half the length (that is the latency), and fade them out towards both
        // ends (a Hann window), so that cutting them off there does no harm.
        self.time.fill(0.0);
        let scale = 1.0 / size as f32;
        for n in 0..size {
            let from = (n + size / 2) % size;
            let window = 0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / size as f32).cos();
            self.time[n] = self.design_time[from] * scale * window;
        }
        let _ =
            forward.process_with_scratch(&mut self.time, &mut self.next_kernel, &mut self.scratch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals;

    const SAMPLE_RATE: f32 = 48_000.0;

    fn prepared(num_channels: usize) -> LinearPhaseFilter {
        let mut filter = LinearPhaseFilter::new();
        filter.prepare(ProcessSpec::new(SAMPLE_RATE, 512, num_channels));
        filter
    }

    fn run(filter: &mut LinearPhaseFilter, input: &[f32], block: usize) -> Vec<f32> {
        let mut output = input.to_vec();
        for chunk in output.chunks_mut(block) {
            filter.process(&mut [chunk]);
        }
        output
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |peak: f32, sample| peak.max(sample.abs()))
    }

    #[test]
    fn without_a_curve_the_sound_comes_out_unchanged_but_late() {
        let mut filter = prepared(1);
        let latency = filter.latency_samples() as usize;
        assert_eq!(latency, 3072);

        let input = signals::white_noise(7, 0.5, 8_000);
        let output = run(&mut filter, &input, 64);
        assert!(peak(&output[..latency]) < 1e-4, "nothing before the latency");
        for n in latency..8_000 {
            assert!((output[n] - input[n - latency]).abs() < 1e-4, "sample {n}");
        }
    }

    #[test]
    fn the_curve_sets_the_level_of_each_frequency() {
        let mut filter = prepared(1);
        filter.set_response(|hz| if hz > 2_000.0 { 0.25 } else { 1.0 });

        let low = run(&mut filter, &signals::sine(500.0, 1.0, SAMPLE_RATE, 12_000), 256);
        assert!((peak(&low[6_000..]) - 1.0).abs() < 0.01);

        filter.reset();
        let high = run(&mut filter, &signals::sine(6_000.0, 1.0, SAMPLE_RATE, 12_000), 256);
        assert!((peak(&high[6_000..]) - 0.25).abs() < 0.01);
    }

    #[test]
    fn a_click_comes_out_symmetric_around_the_latency() {
        let mut filter = prepared(1);
        // A steep lowpass rings a lot: with linear phase, equally before and after.
        filter.set_response(|hz| if hz > 1_000.0 { 0.0 } else { 1.0 });
        let latency = filter.latency_samples() as usize;

        let output = run(&mut filter, &signals::impulse(6_000), 128);
        let middle = (0..output.len()).max_by(|a, b| output[*a].abs().total_cmp(&output[*b].abs()));
        assert_eq!(middle, Some(latency));
        for offset in 1..1_000 {
            let (before, after) = (output[latency - offset], output[latency + offset]);
            assert!((before - after).abs() < 1e-5, "{offset} samples away: {before} and {after}");
        }
    }

    #[test]
    fn the_result_does_not_depend_on_the_block_size() {
        let input = signals::white_noise(3, 0.5, 6_000);
        let curve = |hz: f32| 1.0 + hz / 10_000.0;
        let render = |block: usize| {
            let mut filter = prepared(1);
            filter.set_response(curve);
            run(&mut filter, &input, block)
        };
        let reference = render(1);
        for block in [7, 64, 512, 4_096] {
            assert_eq!(render(block), reference, "block size {block}");
        }
    }

    #[test]
    fn a_new_curve_fades_in_without_a_jump() {
        let mut filter = prepared(1);
        let input = signals::constant(1.0, 12_000);
        let mut output = input.clone();
        let (first, second) = output.split_at_mut(6_000);
        filter.process(&mut [first]);
        filter.set_response(|_| 0.5);
        filter.process(&mut [second]);

        let largest_step =
            output[4_000..].windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        assert!(largest_step < 0.005, "the level jumped by {largest_step}");
        assert!((output[11_999] - 0.5).abs() < 1e-3, "it ends at {}", output[11_999]);
    }

    #[test]
    fn channels_are_filtered_separately_and_alike() {
        let mut filter = prepared(2);
        filter.set_response(|hz| if hz < 300.0 { 2.0 } else { 1.0 });
        let mut left = signals::white_noise(1, 0.5, 5_000);
        let mut right = left.clone();
        let mut other = signals::white_noise(2, 0.5, 5_000);
        filter.process(&mut [&mut left, &mut other]);
        filter.reset();
        let mut silence = vec![0.0; 5_000];
        filter.process(&mut [&mut silence, &mut right]);
        assert_eq!(left, right, "what the other channel carries makes no difference");
    }

    #[test]
    fn a_broken_curve_and_an_unprepared_filter_do_no_harm() {
        let mut unprepared = LinearPhaseFilter::new();
        unprepared.set_response(|_| 1.0);
        unprepared.process(&mut [&mut [1.0, 1.0]]);

        let mut filter = prepared(1);
        filter.set_response(|hz| if hz > 1_000.0 { f32::NAN } else { f32::INFINITY });
        let output = run(&mut filter, &signals::white_noise(5, 0.5, 6_000), 512);
        assert!(output.iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn higher_sample_rates_get_longer_filters_and_about_the_same_delay() {
        let mut filter = LinearPhaseFilter::new();
        filter.prepare(ProcessSpec::new(96_000.0, 512, 2));
        assert_eq!(filter.latency_samples(), 6144);
        filter.prepare(ProcessSpec::new(192_000.0, 512, 2));
        assert_eq!(filter.latency_samples(), 12_288);
    }
}
