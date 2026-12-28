//! # Template MIDI Effect
//!
//! A MIDI effect: notes in, notes out, no sound. Where things are:
//!
//! | File | What it is |
//! |---|---|
//! | [`dsp.rs`](dsp) | What happens to the notes. Plain Rust, tested without a DAW. **Start here.** |
//! | [`params.rs`](params) | What the user and the host can change. |
//! | [`editor.rs`](editor) | The window. |
//! | `lib.rs` (this file) | Presents the three to the host. Rarely needs changes. |
//!
//! Try it: `cargo xtask dev template-midi-effect`. Put it in your DAW:
//! `cargo xtask install template-midi-effect`.
//!
//! ## Where a MIDI effect goes in a DAW
//!
//! CLAP hosts (Bitwig, Reaper) know note effects: put the plugin in front of an instrument.
//! VST3 has no MIDI effects, so there the plugin shows up as an instrument: put it on a
//! track of its own and send that track's MIDI to the instrument (Ableton Live: "MIDI From"
//! on the instrument's track; FL Studio: a MIDI output port in the plugin's wrapper
//! settings).

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::TemplateMidiEffectParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct TemplateMidiEffect {
    params: Arc<TemplateMidiEffectParams>,
    engine: Engine<dsp::TemplateMidiEffect>,
    window: EditorWindow,
}

impl Default for TemplateMidiEffect {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(TemplateMidiEffectParams::default()),
            engine: Engine::new(dsp::TemplateMidiEffect::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for TemplateMidiEffect {
    const NAME: &'static str = "Template MIDI Effect";
    const VENDOR: &'static str = vendor::NAME;
    const URL: &'static str = vendor::URL;
    const EMAIL: &'static str = vendor::EMAIL;
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // An output that stays silent: many hosts only load plugins that have one.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = layouts::MIDI_EFFECT;
    // Notes in and notes out. `MidiCCs` also lets the pitch wheel and controllers through.
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = plugin_kit::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let params = self.params.clone();
        self.window.editor(move |ui| editor::draw(ui, &params))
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
        let settings = self.params.settings();
        self.engine.process(buffer, aux, context, &settings)
    }
}

impl ClapPlugin for TemplateMidiEffect {
    // These two IDs are how hosts tell plugins apart. Never change them after a release:
    // projects that use the plugin would not find it again.
    const CLAP_ID: &'static str = "com.your-name.template-midi-effect";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A MIDI effect");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    // What kind of plugin this is, for the host's browser.
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::NoteEffect, ClapFeature::Utility];
}

impl Vst3Plugin for TemplateMidiEffect {
    const VST3_CLASS_ID: [u8; 16] = *b"TemplateMidiFx01";
    // VST3 has no category for MIDI effects: "instrument" is what hosts expect of a plugin
    // that takes notes.
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

nice_export_clap!(TemplateMidiEffect);
nice_export_vst3!(TemplateMidiEffect);
