//! # Starter Compressor
//!
//! Turns loud parts down, so that loud and quiet end up closer together.
//!
//! This example is about a **second audio input**, the sidechain:
//!
//! - The plugin asks the host for one with its audio layout (`EFFECT_WITH_SIDECHAIN`
//!   below). In a DAW you then choose which track feeds it.
//! - The DSP finds it in `ctx.sidechain` ([`dsp.rs`](dsp)). With the "Sidechain" switch on,
//!   the compressor reacts to that sound instead of to its own input: a bass that ducks
//!   for every kick drum.
//!
//! It also shows a lookahead that costs latency, and an editor that draws what the DSP
//! did over the last seconds ([`editor.rs`](editor)).

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::CompressorParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct Compressor {
    params: Arc<CompressorParams>,
    engine: Engine<dsp::Compressor>,
    window: EditorWindow,
}

impl Default for Compressor {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(CompressorParams::default()),
            engine: Engine::new(dsp::Compressor::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for Compressor {
    const NAME: &'static str = "Starter Compressor";
    const VENDOR: &'static str = vendor::NAME;
    const URL: &'static str = vendor::URL;
    const EMAIL: &'static str = vendor::EMAIL;
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Stereo or mono in and out, plus a sidechain input of the same width.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = layouts::EFFECT_WITH_SIDECHAIN;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = plugin_kit::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let params = self.params.clone();
        // The DSP lends the editor a read-only view of what it measures and does.
        let processor = self.engine.processor();
        let (level, reduction) = (processor.level(), processor.reduction());
        self.window.editor(move |ui| editor::draw(ui, &params, &level, &reduction))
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
        let bypassed = self.params.bypass.value();
        // The engine hands the sidechain in `aux` to the DSP as `ctx.sidechain`.
        self.engine.process_with_bypass(buffer, aux, context, &settings, bypassed)
    }
}

impl ClapPlugin for Compressor {
    const CLAP_ID: &'static str = "com.your-name.starter-compressor";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A compressor with a sidechain input and lookahead");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Compressor,
    ];
}

impl Vst3Plugin for Compressor {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitCompr1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

nice_export_clap!(Compressor);
nice_export_vst3!(Compressor);
