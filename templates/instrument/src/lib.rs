//! # Template Instrument
//!
//! An instrument: notes in, sound out. Where things are:
//!
//! | File | What it is |
//! |---|---|
//! | [`dsp.rs`](dsp) | The sound. Plain Rust, tested without a DAW. **Start here.** |
//! | [`params.rs`](params) | What the user and the host can change. |
//! | [`editor.rs`](editor) | The window. |
//! | `lib.rs` (this file) | Presents the three to the host. Rarely needs changes. |
//!
//! Try it: `cargo xtask dev template-instrument`. Put it in your DAW:
//! `cargo xtask install template-instrument`.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::TemplateInstrumentParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct TemplateInstrument {
    params: Arc<TemplateInstrumentParams>,
    engine: Engine<dsp::TemplateInstrument>,
    window: EditorWindow,
}

impl Default for TemplateInstrument {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(TemplateInstrumentParams::default()),
            engine: Engine::new(dsp::TemplateInstrument::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for TemplateInstrument {
    const NAME: &'static str = "Template Instrument";
    const VENDOR: &'static str = vendor::NAME;
    const URL: &'static str = vendor::URL;
    const EMAIL: &'static str = vendor::EMAIL;
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // No audio input, stereo (or mono) out.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = layouts::INSTRUMENT;
    // Notes only. `MidiConfig::MidiCCs` also brings the pitch wheel and controllers.
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = plugin_kit::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let params = self.params.clone();
        let dsp = self.engine.processor();
        let mut view = editor::View::new(dsp.keyboard(), dsp.sounding_keys());
        let output = self.engine.output_level();
        self.window.editor(move |ui| view.draw(ui, &params, &output))
    }

    fn activate(
        &mut self,
        layout: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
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

impl ClapPlugin for TemplateInstrument {
    // These two IDs are how hosts tell plugins apart. Never change them after a release:
    // projects that use the plugin would not find it again.
    const CLAP_ID: &'static str = "com.your-name.template-instrument";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("An instrument");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    // What kind of plugin this is, for the host's browser.
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
        ClapFeature::Mono,
    ];
}

impl Vst3Plugin for TemplateInstrument {
    const VST3_CLASS_ID: [u8; 16] = *b"TemplateInstrum1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}

nice_export_clap!(TemplateInstrument);
nice_export_vst3!(TemplateInstrument);
