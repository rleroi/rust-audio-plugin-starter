//! # Template Effect
//!
//! An audio effect. Where things are:
//!
//! | File | What it is |
//! |---|---|
//! | [`dsp.rs`](dsp) | The sound. Plain Rust, tested without a DAW. **Start here.** |
//! | [`params.rs`](params) | What the user and the host can change. |
//! | [`editor.rs`](editor) | The window. |
//! | `lib.rs` (this file) | Presents the three to the host. Rarely needs changes. |
//!
//! Try it: `cargo xtask dev template-effect`. Put it in your DAW:
//! `cargo xtask install template-effect`.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::TemplateEffectParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

pub struct TemplateEffect {
    params: Arc<TemplateEffectParams>,
    engine: Engine<dsp::TemplateEffect>,
    window: EditorWindow,
}

impl Default for TemplateEffect {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(TemplateEffectParams::default()),
            engine: Engine::new(dsp::TemplateEffect::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for TemplateEffect {
    const NAME: &'static str = "Template Effect";
    const VENDOR: &'static str = vendor::NAME;
    const URL: &'static str = vendor::URL;
    const EMAIL: &'static str = vendor::EMAIL;
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Stereo or mono, in and out. For a sidechain input: `layouts::EFFECT_WITH_SIDECHAIN`.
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
        let output = self.engine.output_level();
        self.window.editor(move |ui| editor::draw(ui, &params, &output))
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

impl ClapPlugin for TemplateEffect {
    // These two IDs are how hosts tell plugins apart. Never change them after a release:
    // projects that use the plugin would not find it again.
    const CLAP_ID: &'static str = "com.your-name.template-effect";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("An audio effect");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    // What kind of plugin this is, for the host's browser.
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for TemplateEffect {
    const VST3_CLASS_ID: [u8; 16] = *b"TemplateEffect01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx];
}

nice_export_clap!(TemplateEffect);
nice_export_vst3!(TemplateEffect);
