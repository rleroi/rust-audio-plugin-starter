//! # Starter Saturator
//!
//! Turns a signal up into a curve that bends it, which adds harmonics: from a little warmth
//! to plain distortion.
//!
//! The first example that takes time to do its work, and so the one that shows how a plugin
//! deals with **latency**:
//!
//! - Bending a wave creates frequencies that the sample rate cannot hold. The DSP bends at a
//!   higher rate to make room (`dsp_kit::oversample`), and the filters for that delay the
//!   signal by a few dozen samples.
//! - The DSP reports that delay (`Processor::latency_samples`), and the host moves every
//!   other track by as much, so nothing is heard late.
//! - The delay is the same at every setting. A latency that changes while the music plays
//!   makes the host stop and realign all tracks, so plugins avoid it.
//! - The dry signal for the mix knob waits just as long (`dsp_kit::mix::DryWet`).

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::SaturatorParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct Saturator {
    params: Arc<SaturatorParams>,
    engine: Engine<dsp::Saturator>,
    window: EditorWindow,
}

impl Default for Saturator {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(SaturatorParams::default()),
            engine: Engine::new(dsp::Saturator::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for Saturator {
    const NAME: &'static str = "Starter Saturator";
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
        // The DSP lends the editor a read-only view of its input level.
        let input_level = self.engine.processor().input_level();
        self.window.editor(move |ui| editor::draw(ui, &params, &input_level))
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
        self.engine.process_with_bypass(buffer, aux, context, &settings, bypassed)
    }
}

impl ClapPlugin for Saturator {
    const CLAP_ID: &'static str = "com.your-name.starter-saturator";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Drives a signal into a curve, from a little warmth to plain distortion");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Distortion,
    ];
}

impl Vst3Plugin for Saturator {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitSatur1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nice_export_clap!(Saturator);
nice_export_vst3!(Saturator);
