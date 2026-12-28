//! # Starter Arp
//!
//! An arpeggiator: hold a chord and its notes are played one by one, in time with the song.
//! The example of a plugin that makes no sound at all: notes in, notes out.
//!
//! - [`dsp.rs`](dsp): events in and out on their exact sample, the clock of the song, and a
//!   clock of its own for when the song stands still.
//! - [`params.rs`](params): nothing new, and that is the point: a MIDI effect has parameters
//!   like any other plugin.
//! - [`editor.rs`](editor): the pattern drawn with the same function that plays it.
//!
//! ## Where a MIDI effect goes in a DAW
//!
//! Hosts differ, and it is the first thing users ask:
//!
//! - **CLAP hosts** (Bitwig, Reaper) know note effects: put the plugin in front of an
//!   instrument.
//! - **VST3 has no MIDI effects.** The plugin shows up as an instrument. In Ableton Live,
//!   put it on a MIDI track of its own, and on the instrument's track choose that track
//!   (and then the plugin) under "MIDI From". In FL Studio, give the plugin a MIDI output
//!   port in its wrapper settings and the instrument the same input port. Reaper simply
//!   passes the notes on to the next plugin in the chain.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::ArpParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct Arp {
    params: Arc<ArpParams>,
    engine: Engine<dsp::Arp>,
    window: EditorWindow,
}

impl Default for Arp {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(ArpParams::default()),
            engine: Engine::new(dsp::Arp::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for Arp {
    const NAME: &'static str = "Starter Arp";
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
        let dsp = self.engine.processor();
        let mut view =
            editor::View::new(dsp.keyboard(), dsp.held_keys(), dsp.sounding_keys(), dsp.step());
        self.window.editor(move |ui| view.draw(ui, &params))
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
        // A window that closes with the mouse still on a key must not leave a key held.
        if !self.window.is_open() {
            self.engine.processor().keyboard().clear();
        }
        let settings = self.params.settings();
        self.engine.process(buffer, aux, context, &settings)
    }
}

impl ClapPlugin for Arp {
    const CLAP_ID: &'static str = "com.your-name.starter-arp";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Plays the notes of a held chord one by one, in time with the song");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::NoteEffect, ClapFeature::Utility];
}

impl Vst3Plugin for Arp {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitArpeg1";
    // VST3 has no category for MIDI effects: "instrument" is what hosts expect of a plugin
    // that takes notes.
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Tools];
}

nice_export_clap!(Arp);
nice_export_vst3!(Arp);
