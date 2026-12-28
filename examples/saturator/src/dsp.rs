//! The sound of the plugin: the signal is turned up into a curve that bends it.
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.

use dsp_kit::filters::DcBlocker;
use dsp_kit::meter::peak_of_channels;
use dsp_kit::mix::{DryWet, MixLaw};
use dsp_kit::oversample::{Oversampler, Oversampling};
use dsp_kit::{Meter, ProcessContext, ProcessSpec, Processor, Smoother, Tail, num_frames, shapers};

/// The curve that the signal is bent with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Curve {
    /// Rounds the peaks off: warm.
    #[default]
    Soft,
    /// Rounds the top off more than the bottom, like a tube stage: fuller.
    Tube,
    /// Cuts the peaks flat off: harsh, buzzy.
    Hard,
    /// Folds the peaks back down: metallic.
    Fold,
}

impl Curve {
    /// The curve itself: what comes out for a sample that goes in.
    ///
    /// The editor draws with this same function, so the picture cannot disagree with the
    /// sound.
    pub fn shape(self, sample: f32) -> f32 {
        match self {
            Curve::Soft => shapers::tanh(sample),
            Curve::Tube => shapers::asymmetric(sample, 0.7),
            Curve::Hard => shapers::hard_clip(sample),
            Curve::Fold => shapers::fold(sample),
        }
    }
}

/// The parameter values for one block of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// How far the signal is turned up before the curve, as a gain. More bends more.
    pub drive: f32,
    pub curve: Curve,
    pub oversampling: Oversampling,
    /// The volume after the curve, as a gain: to bring the level back.
    pub output: f32,
    /// `0.0` is only the original, `1.0` only the saturated signal.
    pub mix: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            drive: 4.0, // 12 dB
            curve: Curve::Soft,
            oversampling: Oversampling::X2,
            output: 1.0,
            mix: 1.0,
        }
    }
}

#[derive(Debug)]
pub struct Saturator {
    sample_rate: f32,
    /// Runs the curve at a higher sample rate, so the harmonics it adds have room.
    oversampler: Oversampler,
    /// Removes the offset that a lopsided curve adds. One per channel.
    dc_blockers: Vec<DcBlocker>,
    drive: Smoother,
    output: Smoother,
    /// Room for one block of gains: a gliding drive or output, one value per sample.
    gains: Vec<f32>,
    mix: DryWet,
    /// Shows the editor how loud the input is.
    input_level: Meter,
}

impl Default for Saturator {
    fn default() -> Self {
        Self {
            sample_rate: 0.0,
            oversampler: Oversampler::new(),
            dc_blockers: Vec::new(),
            drive: Smoother::linear(20.0),
            output: Smoother::linear(20.0),
            gains: Vec::new(),
            // The saturated signal is a changed copy of the original: a linear mix keeps
            // the level steady all the way.
            mix: DryWet::new(MixLaw::Linear),
            input_level: Meter::new(),
        }
    }
}

impl Saturator {
    /// How long the DC blocker takes to settle after the sound has stopped, in seconds.
    const SETTLING_SECONDS: f32 = 0.25;

    /// A handle for the editor: the level of the input.
    pub fn input_level(&self) -> Meter {
        self.input_level.clone()
    }
}

impl Processor for Saturator {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        self.oversampler.prepare(spec.num_channels);
        self.dc_blockers.resize_with(spec.num_channels, DcBlocker::new);
        for blocker in &mut self.dc_blockers {
            blocker.prepare(spec.sample_rate);
        }
        self.drive.prepare(spec.sample_rate);
        self.output.prepare(spec.sample_rate);
        self.gains.resize(spec.max_block_size, 0.0);
        // Oversampling delays the signal. Delay the dry signal by as much, or mixing the
        // two would hollow out the sound.
        self.mix.prepare(spec, Oversampler::LATENCY);
        self.mix.set_latency(Oversampler::LATENCY);
        self.reset();
    }

    fn reset(&mut self) {
        self.oversampler.reset();
        for blocker in &mut self.dc_blockers {
            blocker.reset();
        }
        self.drive.reset();
        self.output.reset();
        self.mix.reset();
    }

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        _ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        self.oversampler.set(settings.oversampling);
        self.drive.set_target(settings.drive);
        self.output.set_target(settings.output);

        self.input_level.report(peak_of_channels(audio));
        self.mix.capture(audio);

        let frames = num_frames(audio).min(self.gains.len());
        let gains = &mut self.gains[..frames];
        let curve = settings.curve;

        // 1. Turn the signal up, 2. bend it, 3. take out the offset that bending left.
        self.drive.fill(gains);
        for (index, channel) in audio.iter_mut().enumerate() {
            for (sample, drive) in channel.iter_mut().zip(gains.iter()) {
                *sample *= drive;
            }
            self.oversampler.process(index, channel, |sample| curve.shape(sample));
            if let Some(blocker) = self.dc_blockers.get_mut(index) {
                for sample in channel.iter_mut() {
                    *sample = blocker.process(*sample);
                }
            }
        }

        // 4. Bring the level back.
        self.output.fill(gains);
        for channel in audio.iter_mut() {
            for (sample, output) in channel.iter_mut().zip(gains.iter()) {
                *sample *= output;
            }
        }

        self.mix.blend(audio, settings.mix);
    }

    /// The host moves every other track by this much, so that this one is not late.
    ///
    /// The oversampler is equally late at every setting. That is on purpose: a latency that
    /// changes while the music plays makes the host stop and realign everything.
    fn latency_samples(&self) -> u32 {
        Oversampler::LATENCY as u32
    }

    fn tail(&self) -> Tail {
        // What is still inside the oversampler's filters, and the DC blocker settling.
        let settling = (Self::SETTLING_SECONDS * self.sample_rate) as u32;
        Tail::Samples(2 * Oversampler::LATENCY as u32 + settling)
    }
}
