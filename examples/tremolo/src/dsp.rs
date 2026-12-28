//! The sound of the plugin: an LFO turns the volume up and down.
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.

use dsp_kit::filters::OnePole;
use dsp_kit::lfo::Shape;
use dsp_kit::{
    Lfo, NoteValue, ProcessContext, ProcessSpec, Processor, Readout, Smoother, num_frames,
};

/// How fast the volume moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rate {
    /// A fixed number of rounds per second.
    Hz(f32),
    /// One round per note of this length, in time with the song.
    Synced(NoteValue),
}

/// The parameter values for one block of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub rate: Rate,
    /// How far the volume dips: `0.0` not at all, `1.0` down to silence.
    pub depth: f32,
    pub shape: Shape,
}

impl Default for Settings {
    fn default() -> Self {
        Self { rate: Rate::Hz(4.0), depth: 0.5, shape: Shape::Sine }
    }
}

#[derive(Debug)]
pub struct Tremolo {
    lfo: Lfo,
    depth: Smoother,
    /// Rounds off the corners of the LFO. A square wave would otherwise switch the volume
    /// from one sample to the next, and a sudden switch is a click.
    corners: OnePole,
    /// Shows the editor where the LFO is.
    phase: Readout,
}

impl Default for Tremolo {
    fn default() -> Self {
        Self {
            lfo: Lfo::new(),
            depth: Smoother::linear(20.0),
            corners: OnePole::new(),
            phase: Readout::new(),
        }
    }
}

impl Tremolo {
    /// Fast enough to keep a square wave square, slow enough not to click.
    const CORNER_HZ: f32 = 300.0;

    /// A handle for the editor: where in its round the LFO is, from 0 to 1.
    pub fn phase(&self) -> Readout {
        self.phase.clone()
    }
}

/// The volume for one sample: full when the wave is at its top (`1.0`), dipping by `depth`
/// when it is at its bottom (`-1.0`).
///
/// A function of its own, so the editor can draw exactly the curve that you hear.
pub fn gain_at(wave: f32, depth: f32) -> f32 {
    1.0 - depth * (0.5 - 0.5 * wave)
}

impl Processor for Tremolo {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.lfo.prepare(spec.sample_rate);
        self.depth.prepare(spec.sample_rate);
        self.corners.set_cutoff(Self::CORNER_HZ, spec.sample_rate);
        self.reset();
    }

    fn reset(&mut self) {
        self.lfo.reset();
        self.depth.reset();
        // Start at full volume instead of fading in from silence.
        self.corners.reset_to(1.0);
    }

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        self.lfo.set_shape(settings.shape);
        match settings.rate {
            Rate::Hz(hz) => self.lfo.set_rate_hz(hz),
            Rate::Synced(length) => {
                // While the song plays, the LFO takes its place from the song position, so it
                // lines up with the bars wherever playback starts. While stopped it keeps
                // turning at the right speed.
                let position = ctx.transport.position_beats.filter(|_| ctx.transport.playing);
                self.lfo.sync(length, ctx.transport.tempo_bpm_or_default(), position);
            }
        }
        self.depth.set_target(settings.depth);

        for frame in 0..num_frames(audio) {
            let wave = self.lfo.next();
            let gain = self.corners.lowpass(gain_at(wave, self.depth.next()));
            for channel in audio.iter_mut() {
                channel[frame] *= gain;
            }
        }

        self.phase.set(self.lfo.phase());
    }
}
