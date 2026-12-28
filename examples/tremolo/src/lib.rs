//! # Starter Tremolo
//!
//! A tremolo turns the volume up and down, a few times per second. This one can do that
//! freely or in time with the song, with three shapes of movement.
//!
//! It is the plugin that the tutorial in the book builds from scratch, and the first example
//! where the files have real work to do:
//!
//! - [`dsp.rs`](dsp): an LFO from `dsp-kit` and five lines of math.
//! - [`params.rs`](params): a choice between named options (an `enum` parameter), and a speed
//!   that is either in Hz or a note length.
//! - [`editor.rs`](editor): a display that draws what the DSP does, with a dot that follows
//!   the LFO while audio runs.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::TremoloParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct Tremolo {
    params: Arc<TremoloParams>,
    engine: Engine<dsp::Tremolo>,
    window: EditorWindow,
}

impl Default for Tremolo {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(TremoloParams::default()),
            engine: Engine::new(dsp::Tremolo::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for Tremolo {
    const NAME: &'static str = "Starter Tremolo";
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
        // The DSP lends the editor a read-only view of its LFO position.
        let phase = self.engine.processor().phase();
        self.window.editor(move |ui| editor::draw(ui, &params, &phase))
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

impl ClapPlugin for Tremolo {
    const CLAP_ID: &'static str = "com.your-name.starter-tremolo";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Moves the volume up and down, freely or in time with the song");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Tremolo];
}

impl Vst3Plugin for Tremolo {
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitTremol";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nice_export_clap!(Tremolo);
nice_export_vst3!(Tremolo);
