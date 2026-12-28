//! # Starter Analyzer
//!
//! A spectrum analyzer and an oscilloscope. The sound passes through untouched.
//!
//! This example is about getting **audio from the audio thread to the screen**:
//!
//! - The audio thread may never wait, so it cannot hand over audio with a lock. It writes
//!   the latest samples into a `dsp_kit::Scope`, which the editor reads whenever it draws
//!   ([`dsp.rs`](dsp)).
//! - The heavy part, the FFT, runs in the editor: on the GUI thread, once per frame
//!   ([`editor.rs`](editor)).
//! - When the editor is closed, nobody looks, and the DSP skips the copying too
//!   (`watched` in its settings, filled in below).
//!
//! It is also the first editor that remembers things between frames, and so is a struct
//! instead of one function.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::AnalyzerParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct Analyzer {
    params: Arc<AnalyzerParams>,
    engine: Engine<dsp::Analyzer>,
    window: EditorWindow,
}

impl Default for Analyzer {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(AnalyzerParams::default()),
            engine: Engine::new(dsp::Analyzer::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for Analyzer {
    const NAME: &'static str = "Starter Analyzer";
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
        // The editor gets handles to what the DSP shares: the latest audio, the sample rate.
        let processor = self.engine.processor();
        let mut view = editor::View::new(processor.scope(), processor.sample_rate());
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
        // Nothing here comes from a parameter: the one thing the DSP wants to know is
        // whether the editor is open.
        let settings = dsp::Settings { watched: self.window.is_open() };
        // An analyzer changes nothing, so there is nothing to bypass.
        self.engine.process(buffer, aux, context, &settings)
    }
}

impl ClapPlugin for Analyzer {
    const CLAP_ID: &'static str = "com.your-name.starter-analyzer";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A spectrum analyzer and oscilloscope");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Analyzer,
        ClapFeature::Utility,
    ];
}

impl Vst3Plugin for Analyzer {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitAnalyz";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Analyzer];
}

nice_export_clap!(Analyzer);
nice_export_vst3!(Analyzer);
