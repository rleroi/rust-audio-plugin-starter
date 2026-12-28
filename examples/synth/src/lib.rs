//! # Starter Synth
//!
//! A synthesizer with sixteen voices: an oscillator, a filter and an envelope per note. The
//! first example that is played instead of fed with audio, and the one that shows everything
//! around notes:
//!
//! - [`dsp.rs`](dsp): voices and who gets one (`dsp_kit::voice::Voices`), notes that start
//!   on their exact sample, expression per note (MPE: pitch bend, pressure and slide for
//!   every finger), and modulation per voice by the host (CLAP).
//! - [`params.rs`](params): a parameter stored in one unit and shown in another, and one
//!   that hosts can modulate per voice.
//! - [`editor.rs`](editor): presets, an envelope to drag, and a keyboard to click on that
//!   lights up with what is played.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::SynthParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct Synth {
    params: Arc<SynthParams>,
    engine: Engine<dsp::Synth>,
    window: EditorWindow,
}

impl Default for Synth {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(SynthParams::default()),
            engine: Engine::new(dsp::Synth::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for Synth {
    const NAME: &'static str = "Starter Synth";
    const VENDOR: &'static str = vendor::NAME;
    const URL: &'static str = vendor::URL;
    const EMAIL: &'static str = vendor::EMAIL;
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // No audio input, stereo (or mono) out.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = layouts::INSTRUMENT;
    // Notes, and also the pitch wheel, pressure and controllers: MPE needs those.
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = plugin_kit::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let params = self.params.clone();
        let processor = self.engine.processor();
        // The editor presses keys and sees which ones sound; the DSP does the playing.
        let mut view = editor::View::new(processor.keyboard(), processor.sounding_keys());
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

impl ClapPlugin for Synth {
    const CLAP_ID: &'static str = "com.your-name.starter-synth";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A polyphonic synthesizer with per-note expression and presets");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
        ClapFeature::Mono,
    ];
    // Lets a CLAP host modulate the cutoff of every voice on its own
    // (see `cutoff_param` in `params.rs`).
    const CLAP_POLY_MODULATION_CONFIG: Option<PolyModulationConfig> = Some(PolyModulationConfig {
        max_voice_capacity: dsp::VOICES as u32,
        supports_overlapping_voices: true,
    });
}

impl Vst3Plugin for Synth {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitSynth1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth, Vst3SubCategory::Stereo];
}

nice_export_clap!(Synth);
nice_export_vst3!(Synth);
