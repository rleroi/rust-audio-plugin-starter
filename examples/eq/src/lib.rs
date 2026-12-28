//! # Starter EQ
//!
//! A four-band equalizer: a low shelf, two bells and a high shelf.
//!
//! This example is about a **display you can grab**:
//!
//! - The curve on screen comes from the same function that makes the filters of the DSP
//!   (`Band::filter` in [`dsp.rs`](dsp)), so the picture cannot disagree with the sound.
//! - Every band has a handle to drag. Handles report what the user wants in Hz and dB, and
//!   the editor passes that on to the parameters ([`editor.rs`](editor)).
//! - Four bands share one small struct of parameters ([`params.rs`](params)).
//! - Filters must not be swapped under running audio in one go: the DSP lets the settings
//!   glide and follows them every few samples.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::EqParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct Equalizer {
    params: Arc<EqParams>,
    engine: Engine<dsp::Equalizer>,
    window: EditorWindow,
}

impl Default for Equalizer {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(EqParams::default()),
            engine: Engine::new(dsp::Equalizer::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for Equalizer {
    const NAME: &'static str = "Starter EQ";
    const VENDOR: &'static str = vendor::NAME;
    const URL: &'static str = vendor::URL;
    const EMAIL: &'static str = vendor::EMAIL;
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = layouts::EFFECT;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = plugin_kit::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let params = self.params.clone();
        // The editor gets handles to what the DSP shares: its latest output and the sample
        // rate. The engine adds the level for the output meter.
        let processor = self.engine.processor();
        let mut view = editor::View::new(processor.scope(), processor.sample_rate());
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
        // The spectrum is only worth feeding while somebody can see it.
        let settings = dsp::Settings { watched: self.window.is_open(), ..self.params.settings() };
        let bypassed = self.params.bypass.value();
        self.engine.process_with_bypass(buffer, aux, context, &settings, bypassed)
    }
}

impl ClapPlugin for Equalizer {
    const CLAP_ID: &'static str = "com.your-name.starter-eq";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A four-band equalizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Equalizer];
}

impl Vst3Plugin for Equalizer {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitEqual1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nice_export_clap!(Equalizer);
nice_export_vst3!(Equalizer);
