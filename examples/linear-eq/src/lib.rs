//! # Starter Linear EQ
//!
//! The four-band equalizer of `examples/eq` once more, as a **linear-phase** equalizer:
//! the kind used in mastering, and wherever the equalized sound is mixed with the original.
//!
//! This example is about **latency**:
//!
//! - An ordinary equalizer answers at once, and shifts the frequencies around each band a
//!   little in time. A linear-phase one shifts nothing against anything, and for that the
//!   whole signal has to be late: 64 ms here.
//! - The plugin tells the host how late it is ([`dsp.rs`](dsp), `latency_samples`), and the
//!   host makes up for it. The bypass switch delays the unprocessed sound by the same
//!   amount, so switching it does not make the music jump.
//! - The sound is filtered with FFTs, by `dsp_kit::filters::LinearPhaseFilter`. All the
//!   plugin does is hand it the curve.
//!
//! The window, the parameters and the curve are those of the ordinary equalizer. Put both
//! on a drum loop and compare: with steep, narrow settings, this one has a faint swell
//! *before* each hit ("pre-ringing"). That is the price of linear phase.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::LinearEqParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct LinearEqualizer {
    params: Arc<LinearEqParams>,
    engine: Engine<dsp::LinearEqualizer>,
    window: EditorWindow,
}

impl Default for LinearEqualizer {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(LinearEqParams::default()),
            engine: Engine::new(dsp::LinearEqualizer::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for LinearEqualizer {
    const NAME: &'static str = "Starter Linear EQ";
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

impl ClapPlugin for LinearEqualizer {
    const CLAP_ID: &'static str = "com.your-name.starter-linear-eq";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A four-band linear-phase equalizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Equalizer];
}

impl Vst3Plugin for LinearEqualizer {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitLinEq1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nice_export_clap!(LinearEqualizer);
nice_export_vst3!(LinearEqualizer);
