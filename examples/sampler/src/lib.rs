//! # Starter Sampler
//!
//! Plays an audio file from the keyboard. The example for everything that is too slow for
//! the audio thread, and how to do it anyway:
//!
//! - [`loader.rs`](loader): reading audio files, and the `Library` that keeps track of what
//!   is loaded.
//! - [`dsp.rs`](dsp): receiving a recording from another thread without ever waiting for it
//!   (`dsp_kit::handoff`), and playing it at any pitch.
//! - [`params.rs`](params): saving something with the project that is not a parameter (the
//!   path of the file).
//! - `lib.rs`, this file: a background task, which is where the "open file" dialog and the
//!   reading of the file happen.
//! - [`editor.rs`](editor): a waveform with a playhead.

pub mod dsp;
pub mod editor;
pub mod loader;
pub mod params;

use loader::Library;
use nice_plug::prelude::*;
use params::SamplerParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct Sampler {
    params: Arc<SamplerParams>,
    engine: Engine<dsp::Sampler>,
    window: EditorWindow,
    library: Arc<Library>,
}

/// Work that must not happen on the audio thread, and should not hold up the window either.
/// The framework runs it on a background thread: see [`Plugin::task_executor`].
pub enum Task {
    /// Ask the user for a file and load it.
    ChooseSample,
}

impl Default for Sampler {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        let engine = Engine::new(dsp::Sampler::default());
        let library = Arc::new(Library::new(engine.processor().loader()));
        Self {
            params: Arc::new(SamplerParams::default()),
            engine,
            window: EditorWindow::new(width, height),
            library,
        }
    }
}

impl Plugin for Sampler {
    const NAME: &'static str = "Starter Sampler";
    const VENDOR: &'static str = vendor::NAME;
    const URL: &'static str = vendor::URL;
    const EMAIL: &'static str = vendor::EMAIL;
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = layouts::INSTRUMENT;
    // Notes and the pitch wheel.
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = plugin_kit::Editor;
    type SysExMessage = ();
    type BackgroundTask = Task;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    /// What to do with a [`Task`]. This runs on a background thread, where waiting for the
    /// user and for the disk harms nobody.
    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let (library, params) = (self.library.clone(), self.params.clone());
        Box::new(move |task| match task {
            Task::ChooseSample => {
                // The dialog belongs to the system, not to us: if it fails badly, that must
                // not take the host down with it.
                let dialog = || {
                    rfd::FileDialog::new()
                        .set_title("Choose a sample")
                        .add_filter("Audio", loader::EXTENSIONS)
                        .pick_file()
                };
                let chosen = std::panic::catch_unwind(dialog).ok().flatten();
                if let Some(path) = chosen
                    && library.load(&path)
                {
                    // Remember the file, so the project finds it again.
                    params.set_sample_path(&path.to_string_lossy());
                }
            }
        })
    }

    fn editor(&mut self, async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let params = self.params.clone();
        let dsp = self.engine.processor();
        let mut view = editor::View::new(
            self.library.clone(),
            dsp.keyboard(),
            dsp.sounding_keys(),
            dsp.playhead(),
            // The button in the window only asks. The work is the background task above.
            move || async_executor.execute_background(Task::ChooseSample),
        );
        let output = self.engine.output_level();
        self.window.editor(move |ui| view.draw(ui, &params, &output))
    }

    fn activate(
        &mut self,
        layout: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // A project or preset was opened: its file has to be in place before the first
        // note. Reading it right here is fine: this is not the audio thread, and an
        // offline render must not start without its sound.
        self.library.restore(&self.params.sample_path());
        self.engine.activate(layout, config, context)
    }

    fn reset(&mut self) {
        self.engine.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // A window that closes with the mouse still on a key must not leave a note hanging.
        if !self.window.is_open() {
            self.engine.processor().keyboard().clear();
        }
        let settings = self.params.settings();
        self.engine.process(buffer, aux, context, &settings)
    }
}

impl ClapPlugin for Sampler {
    const CLAP_ID: &'static str = "com.your-name.starter-sampler";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Plays an audio file from the keyboard");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::Instrument, ClapFeature::Sampler, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for Sampler {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitSampl1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Sampler, Vst3SubCategory::Stereo];
}

nice_export_clap!(Sampler);
nice_export_vst3!(Sampler);
