//! The audio side of the plugin: a compressor in three steps.
//!
//! 1. **How loud is it?** Look at the sound, or at another sound: the sidechain.
//! 2. **How much should it be turned down?** Ask the curve, and follow its answer at the
//!    speed of the attack and release times.
//! 3. **Turn it down.**
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.

use dsp_kit::dynamics::GainComputer;
use dsp_kit::envelope::EnvelopeFollower;
use dsp_kit::math::{db_to_gain, gain_to_db};
use dsp_kit::{
    DelayLine, Meter, ProcessContext, ProcessSpec, Processor, Smoother, Tail, num_frames,
};

/// How far the compressor can look ahead, in milliseconds.
pub const LOOKAHEAD_MS: f32 = 5.0;

/// What the DSP needs to know for one block of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// From which level on the sound is turned down, and how strongly.
    pub curve: GainComputer,
    /// How fast the compressor turns down when the sound gets louder, in milliseconds.
    pub attack_ms: f32,
    /// How fast it lets go again when the sound gets quieter, in milliseconds.
    pub release_ms: f32,
    /// Gain after the compression, as a factor: makes up for the level that was lost.
    pub makeup: f32,
    /// React to the sidechain input instead of to the sound itself.
    pub sidechain: bool,
    /// Start turning down a little before a loud sound arrives.
    pub lookahead: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            curve: GainComputer { threshold_db: -18.0, ratio: 4.0, knee_db: 6.0 },
            attack_ms: 10.0,
            release_ms: 120.0,
            makeup: 1.0,
            sidechain: false,
            lookahead: false,
        }
    }
}

#[derive(Debug)]
pub struct Compressor {
    sample_rate: f32,
    /// The lookahead time in samples. Also the latency of the plugin.
    lookahead_samples: usize,
    /// Holds the sound back by the lookahead time: one line per channel.
    lines: Vec<DelayLine>,
    /// Holds the measured level back as long, for when the lookahead is switched off.
    level_line: DelayLine,
    /// Follows the reduction that the curve asks for, in dB.
    reduction_db: EnvelopeFollower,
    makeup: Smoother,
    /// Scratch space: first the level, then the gain for every sample of a block.
    gains: Vec<f32>,
    /// For the editor: the loudest level that was measured, and the most reduction in dB.
    level: Meter,
    reduction: Meter,
}

impl Default for Compressor {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            lookahead_samples: 1,
            lines: Vec::new(),
            level_line: DelayLine::new(),
            reduction_db: EnvelopeFollower::new(),
            makeup: Smoother::linear(20.0),
            gains: Vec::new(),
            level: Meter::new(),
            reduction: Meter::new(),
        }
    }
}

impl Compressor {
    /// A handle for the editor: the loudest level the compressor has measured, as an
    /// amplitude. That is the level of the sidechain when that is what it listens to.
    pub fn level(&self) -> Meter {
        self.level.clone()
    }

    /// A handle for the editor: by how many dB the sound was turned down the most.
    pub fn reduction(&self) -> Meter {
        self.reduction.clone()
    }
}

impl Processor for Compressor {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        self.lookahead_samples =
            ((LOOKAHEAD_MS * 0.001 * spec.sample_rate).round() as usize).max(1);

        self.lines.resize_with(spec.num_channels, DelayLine::new);
        for line in &mut self.lines {
            line.set_max_delay(self.lookahead_samples);
        }
        self.level_line.set_max_delay(self.lookahead_samples);
        self.makeup.prepare(spec.sample_rate);
        self.gains.resize(spec.max_block_size, 1.0);
        self.reset();
    }

    fn reset(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.level_line.clear();
        self.reduction_db.reset();
        self.makeup.reset();
    }

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        self.reduction_db.set_times(settings.attack_ms, settings.release_ms, self.sample_rate);
        self.makeup.set_target(settings.makeup);
        let frames = num_frames(audio).min(self.gains.len());
        let gains = &mut self.gains[..frames];

        // 1. How loud is it? The loudest of the channels counts, so that left and right are
        //    always turned down together and the stereo picture stays where it is.
        //
        //    A host that has nothing connected to the sidechain sends silence. One that has
        //    no sidechain at all sends an empty input: then the sound itself is used.
        if settings.sidechain && !ctx.sidechain.is_empty() {
            for (frame, level) in gains.iter_mut().enumerate() {
                *level = ctx.sidechain.peak_at(frame);
            }
        } else {
            gains.fill(0.0);
            for channel in audio.iter() {
                for (level, sample) in gains.iter_mut().zip(channel.iter()) {
                    *level = level.max(sample.abs());
                }
            }
        }

        // 2. How much should it be turned down? `gains` holds levels going in, and gains
        //    coming out.
        let (mut loudest, mut most_reduction_db) = (0.0_f32, 0.0_f32);
        for value in gains.iter_mut() {
            // The sound comes out `lookahead_samples` late (step 3). Looking ahead means
            // measuring the level now; not looking ahead, measuring it just as late.
            let late_level = self.level_line.read(self.lookahead_samples);
            self.level_line.write(*value);
            let level = if settings.lookahead { *value } else { late_level };

            // The curve says how far down a sound of this level should go. That answer jumps
            // around as fast as the sound does; following it at the speed of the attack and
            // release times is what makes it a compressor and not a distortion.
            let wanted_db = -settings.curve.gain_db(gain_to_db(level));
            let reduction_db = self.reduction_db.process(wanted_db);
            *value = db_to_gain(-reduction_db) * self.makeup.next();

            loudest = loudest.max(level);
            most_reduction_db = most_reduction_db.max(reduction_db);
        }
        self.level.report(loudest);
        self.reduction.report(most_reduction_db);

        // 3. Turn it down: the sound of a moment ago, times the gain.
        for (channel, line) in audio.iter_mut().zip(&mut self.lines) {
            for (sample, gain) in channel.iter_mut().zip(gains.iter()) {
                let late_sample = line.read(self.lookahead_samples);
                line.write(*sample);
                *sample = late_sample * gain;
            }
        }
    }

    /// The sound is held back by the lookahead time, whether the lookahead is on or not:
    /// a latency that changes while the music plays makes the host stop and realign
    /// everything.
    fn latency_samples(&self) -> u32 {
        self.lookahead_samples as u32
    }

    fn tail(&self) -> Tail {
        // What is still in the delay lines when the input stops.
        Tail::Samples(self.lookahead_samples as u32)
    }
}
