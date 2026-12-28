//! # Starter Delay
//!
//! Echoes: freely timed or in step with the song, with feedback, damping and ping-pong.
//!
//! The first example whose DSP *remembers*: the echoes are yesterday's input, kept in delay
//! lines. That brings three new duties, and this plugin shows each of them:
//!
//! - **Memory is set aside in `prepare`**, for the longest delay there can be, and never in
//!   `process` ([`dsp.rs`](dsp)).
//! - **`reset` clears it**, or the echoes of the previous song would play into the next.
//! - **The plugin has a tail**: sound that still comes out after the input has stopped. The
//!   DSP says how long (`Processor::tail`), so the host keeps it running.
//!
//! The editor ([`editor.rs`](editor)) draws a display of its own on a `ui_kit::Screen`:
//! one bar per echo.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::DelayParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct Delay {
    params: Arc<DelayParams>,
    engine: Engine<dsp::Delay>,
    window: EditorWindow,
}

impl Default for Delay {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(DelayParams::default()),
            engine: Engine::new(dsp::Delay::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for Delay {
    const NAME: &'static str = "Starter Delay";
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
        // The DSP lends the editor a read-only view of its delay time.
        let seconds = self.engine.processor().seconds();
        self.window.editor(move |ui| editor::draw(ui, &params, &seconds))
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

impl ClapPlugin for Delay {
    const CLAP_ID: &'static str = "com.your-name.starter-delay";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Echoes, freely timed or in step with the song");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Delay];
}

impl Vst3Plugin for Delay {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitDelay1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Delay];
}

nice_export_clap!(Delay);
nice_export_vst3!(Delay);
