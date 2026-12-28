//! The audio side of the plugin: it lets the sound through untouched, and keeps a copy of the
//! latest stretch of it for the editor to look at.
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.

use dsp_kit::{ProcessContext, ProcessSpec, Processor, Readout, Scope};

/// How many samples the editor can look back: enough for one spectrum.
pub const SCOPE_SAMPLES: usize = 4096;

/// What the DSP needs to know for one block of audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// Whether anybody is looking: the editor is open. If not, there is no point in
    /// copying audio for it.
    pub watched: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { watched: true }
    }
}

#[derive(Debug)]
pub struct Analyzer {
    /// The latest samples, for the editor.
    ///
    /// This is how audio gets from the audio thread to the screen. The audio thread must
    /// never wait for the editor (no locks!), so the two share a `Scope`: a ring of numbers
    /// that one side writes and the other reads, without either holding up the other.
    scope: Scope,
    /// Tells the editor the sample rate, which it needs to put frequencies on its axis.
    sample_rate: Readout,
}

impl Default for Analyzer {
    fn default() -> Self {
        // The scope is made here and not in `prepare`: the editor gets its handle when the
        // plugin is created, and that handle has to stay valid.
        Self { scope: Scope::new(SCOPE_SAMPLES), sample_rate: Readout::new() }
    }
}

impl Analyzer {
    /// A handle for the editor: the latest samples.
    pub fn scope(&self) -> Scope {
        self.scope.clone()
    }

    /// A handle for the editor: the sample rate in Hz. Zero until the host has set one.
    pub fn sample_rate(&self) -> Readout {
        self.sample_rate.clone()
    }
}

impl Processor for Analyzer {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate.set(spec.sample_rate);
    }

    fn reset(&mut self) {}

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        _ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        // The audio itself is left alone. All this does is take a copy, and only when
        // someone is looking.
        if settings.watched {
            self.scope.write_mono(audio);
        }
    }
}
