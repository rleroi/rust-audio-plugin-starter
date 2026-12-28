//! Click-free bypass for any effect.

use crate::delay_line::DelayLine;
use crate::process::{ProcessContext, ProcessSpec, Processor, Tail, num_frames};
use crate::smooth::Smoother;

/// Wraps an effect and adds a bypass switch that does not click and stays in time.
///
/// Simply skipping the effect when bypassed has two problems:
///
/// 1. **Clicks.** The signal jumps from processed to unprocessed in the middle of a waveform.
///    This crossfades between the two over a few milliseconds instead.
/// 2. **Timing.** If the effect reports latency, the host keeps compensating for it while
///    bypassed. So the unprocessed signal must be delayed by the same amount, or the track
///    shifts in time when you press bypass.
///
/// While fully bypassed the wrapped effect is not run at all (it costs no CPU), and it is
/// [`reset`](Processor::reset) when it comes back so no stale echoes play.
///
/// Your DSP does not need to know any of this: the plugin shell wraps it for you.
#[derive(Debug)]
pub struct SoftBypass<P> {
    inner: P,
    /// One per channel: delays the unprocessed signal by the effect's latency.
    delays: Vec<DelayLine>,
    /// One per channel: the delayed, unprocessed signal of the current block.
    dry: Vec<Vec<f32>>,
    /// 1.0 = effect only, 0.0 = unprocessed only.
    mix: Smoother,
    fully_bypassed: bool,
}

impl<P: Processor> SoftBypass<P> {
    /// Length of the crossfade between processed and unprocessed.
    pub const FADE_MS: f32 = 10.0;

    pub fn new(inner: P) -> Self {
        Self {
            inner,
            delays: Vec::new(),
            dry: Vec::new(),
            mix: Smoother::linear(Self::FADE_MS),
            fully_bypassed: false,
        }
    }

    /// The wrapped effect.
    pub fn inner(&self) -> &P {
        &self.inner
    }

    /// The wrapped effect, mutably.
    pub fn inner_mut(&mut self) -> &mut P {
        &mut self.inner
    }

    /// See [`Processor::prepare`]. Allocates.
    pub fn prepare(&mut self, spec: ProcessSpec) {
        self.inner.prepare(spec);

        let max_latency = self.inner.max_latency_samples() as usize;
        self.delays.resize_with(spec.num_channels, DelayLine::new);
        for delay in &mut self.delays {
            delay.set_max_delay(max_latency);
        }
        self.dry.resize_with(spec.num_channels, Vec::new);
        for dry in &mut self.dry {
            dry.clear();
            dry.resize(spec.max_block_size, 0.0);
        }
        self.mix.prepare(spec.sample_rate);
        self.fully_bypassed = false;
    }

    /// See [`Processor::reset`]. Does not allocate.
    pub fn reset(&mut self) {
        self.inner.reset();
        for delay in &mut self.delays {
            delay.clear();
        }
        self.mix.reset();
        self.fully_bypassed = false;
    }

    /// See [`Processor::process`]. With `bypassed` set, the audio passes through unprocessed.
    pub fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        ctx: &mut ProcessContext<'_>,
        settings: &P::Settings,
        bypassed: bool,
    ) {
        let frames = num_frames(audio);
        let prepared_for_this_block =
            audio.len() <= self.dry.len() && self.dry.first().is_none_or(|dry| frames <= dry.len());
        if !prepared_for_this_block {
            // The host broke its promise about block size or channel count. We have no room
            // to keep an unprocessed copy, so fall back to a hard switch.
            if !bypassed {
                self.inner.process(audio, ctx, settings);
            }
            return;
        }

        if self.fully_bypassed && !bypassed {
            // Coming back: do not replay whatever was in the effect when it was switched off.
            self.inner.reset();
        }
        self.mix.set_target(if bypassed { 0.0 } else { 1.0 });

        // Keep a copy of the input, delayed by the effect's latency.
        let latency = (self.inner.latency_samples() as usize)
            .min(self.delays.first().map_or(0, DelayLine::max_delay));
        for ((channel, delay), dry) in audio.iter().zip(&mut self.delays).zip(&mut self.dry) {
            let dry = &mut dry[..frames];
            if latency == 0 {
                dry.copy_from_slice(channel);
            } else {
                for (delayed, input) in dry.iter_mut().zip(channel.iter()) {
                    *delayed = delay.read(latency);
                    delay.write(*input);
                }
            }
        }

        if bypassed && !self.mix.is_smoothing() {
            for (channel, dry) in audio.iter_mut().zip(&self.dry) {
                channel.copy_from_slice(&dry[..frames]);
            }
            self.fully_bypassed = true;
            return;
        }
        self.fully_bypassed = false;

        self.inner.process(audio, ctx, settings);

        if self.mix.is_smoothing() {
            for frame in 0..frames {
                let mix = self.mix.next();
                for (channel, dry) in audio.iter_mut().zip(&self.dry) {
                    let dry = dry[frame];
                    channel[frame] = dry + (channel[frame] - dry) * mix;
                }
            }
        }
    }

    /// See [`Processor::latency_samples`]. The same whether bypassed or not.
    pub fn latency_samples(&self) -> u32 {
        self.inner.latency_samples()
    }

    /// See [`Processor::tail`].
    pub fn tail(&self) -> Tail {
        if self.fully_bypassed { Tail::None } else { self.inner.tail() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventBuffer;
    use crate::transport::Transport;

    /// Flips the polarity and delays by `latency` samples, and counts how often it was reset.
    #[derive(Default)]
    struct DelayedInverter {
        latency: usize,
        line: DelayLine,
        resets: usize,
    }

    impl Processor for DelayedInverter {
        type Settings = ();

        fn prepare(&mut self, _spec: ProcessSpec) {
            self.line.set_max_delay(self.latency.max(1));
        }

        fn reset(&mut self) {
            self.line.clear();
            self.resets += 1;
        }

        fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext<'_>, _: &()) {
            // Mono is enough for this test.
            for sample in audio[0].iter_mut() {
                let input = *sample;
                *sample = if self.latency == 0 { -input } else { -self.line.read(self.latency) };
                self.line.write(input);
            }
        }

        fn latency_samples(&self) -> u32 {
            self.latency as u32
        }
    }

    const BLOCK: usize = 64;
    const FADE_SAMPLES: usize = 480; // 10 ms at 48 kHz

    fn bypass_with_latency(latency: usize) -> SoftBypass<DelayedInverter> {
        let mut bypass = SoftBypass::new(DelayedInverter { latency, ..Default::default() });
        bypass.prepare(ProcessSpec::new(48_000.0, BLOCK, 1));
        bypass
    }

    /// Runs `input` through in blocks, with `bypassed(sample_index)` deciding the switch.
    fn run(
        bypass: &mut SoftBypass<DelayedInverter>,
        input: &[f32],
        bypassed: impl Fn(usize) -> bool,
    ) -> Vec<f32> {
        let transport = Transport::stopped();
        let mut events_out = EventBuffer::default();
        let mut output = input.to_vec();
        for (index, block) in output.chunks_mut(BLOCK).enumerate() {
            let mut ctx = ProcessContext::new(&transport, &mut events_out);
            bypass.process(&mut [block], &mut ctx, &(), bypassed(index * BLOCK));
        }
        output
    }

    #[test]
    fn active_output_is_the_effect() {
        let input = vec![0.5; 256];
        let output = run(&mut bypass_with_latency(0), &input, |_| false);
        assert!(output.iter().all(|sample| *sample == -0.5));
    }

    #[test]
    fn starting_bypassed_passes_audio_through_untouched_and_skips_the_effect() {
        let input: Vec<f32> = (0..256).map(|index| index as f32).collect();
        let mut bypass = bypass_with_latency(0);
        let output = run(&mut bypass, &input, |_| true);
        assert_eq!(output, input);
        assert_eq!(bypass.tail(), Tail::None);
    }

    #[test]
    fn bypassed_signal_is_delayed_by_the_latency() {
        let input: Vec<f32> = (0..256).map(|index| index as f32).collect();
        let output = run(&mut bypass_with_latency(16), &input, |_| true);
        assert!(output[..16].iter().all(|sample| *sample == 0.0));
        assert_eq!(output[16..], input[..240]);
    }

    #[test]
    fn switching_crossfades_instead_of_jumping() {
        // A constant input makes the effect output -1 and the bypassed output +1. A hard switch
        // would jump by 2.0 in one sample.
        let input = vec![1.0; 2048];
        let switch_at = 512;
        let output = run(&mut bypass_with_latency(0), &input, |index| index >= switch_at);

        assert_eq!(output[switch_at - 1], -1.0);
        let largest_step =
            output.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
        assert!(largest_step < 2.0 / FADE_SAMPLES as f32 * 1.01, "step of {largest_step}");
        assert!(output[switch_at + FADE_SAMPLES..].iter().all(|sample| *sample == 1.0));
    }

    #[test]
    fn effect_is_reset_when_it_comes_back_from_bypass() {
        let input = vec![1.0; 4096];
        let mut bypass = bypass_with_latency(0);
        let resets_before = bypass.inner().resets;
        // Bypassed for the first half (long enough to finish the fade), then active again.
        run(&mut bypass, &input, |index| index < 2048);
        assert_eq!(bypass.inner().resets, resets_before + 1);
    }

    #[test]
    fn oversized_blocks_fall_back_to_a_hard_switch() {
        let mut bypass = bypass_with_latency(0);
        let transport = Transport::stopped();
        let mut events_out = EventBuffer::default();
        let mut block = vec![1.0; BLOCK * 4];

        let mut ctx = ProcessContext::new(&transport, &mut events_out);
        bypass.process(&mut [&mut block[..]], &mut ctx, &(), false);
        assert!(block.iter().all(|sample| *sample == -1.0));

        let mut ctx = ProcessContext::new(&transport, &mut events_out);
        bypass.process(&mut [&mut block[..]], &mut ctx, &(), true);
        assert!(block.iter().all(|sample| *sample == -1.0), "bypassed: left untouched");
    }
}
