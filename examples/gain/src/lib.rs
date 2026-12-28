//! # Starter Gain
//!
//! The smallest complete plugin: one knob that makes the signal louder or quieter, a bypass
//! switch and a level meter. Start here to see how a plugin is put together.
//!
//! | File | What it is | Depends on |
//! |---|---|---|
//! | [`dsp.rs`](dsp) | The sound. Plain Rust, tested without a DAW. | `dsp-kit` |
//! | [`params.rs`](params) | What the user and the host can change. | the framework, `dsp.rs` |
//! | [`editor.rs`](editor) | The window. | `ui-kit`, `params.rs` |
//! | `lib.rs` (this file) | Connects the three and presents them to the host. | all of it |
//!
//! The arrows only ever point one way: the DSP knows nothing about parameters or windows, so
//! it can be run, tested and benchmarked on its own.

pub mod dsp;
pub mod editor;
pub mod params;

use nice_plug::prelude::*;
use params::GainParams;
use plugin_kit::{EditorWindow, Engine, layouts, vendor};
use std::sync::Arc;

/// The plugin as the host sees it. The host creates one of these for every instance of the
/// plugin in a project.
pub struct Gain {
    /// Shared with the host and the window, hence the `Arc`.
    params: Arc<GainParams>,
    /// Runs the DSP: feeds it the host's audio, handles bypass, measures the output level.
    engine: Engine<dsp::Gain>,
    window: EditorWindow,
}

impl Default for Gain {
    fn default() -> Self {
        let (width, height) = editor::SIZE;
        Self {
            params: Arc::new(GainParams::default()),
            engine: Engine::new(dsp::Gain::default()),
            window: EditorWindow::new(width, height),
        }
    }
}

impl Plugin for Gain {
    const NAME: &'static str = "Starter Gain";
    // Who makes this plugin: set once for all your plugins, in `vendor.toml`.
    const VENDOR: &'static str = vendor::NAME;
    const URL: &'static str = vendor::URL;
    const EMAIL: &'static str = vendor::EMAIL;
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // An effect: stereo in and out, or mono in and out.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = layouts::EFFECT;
    // Automation takes effect at the exact sample, not at the start of the next block.
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = plugin_kit::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    /// The host asks for the window once. What the window needs is moved into it here.
    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        let params = self.params.clone();
        let output = self.engine.output_level();
        self.window.editor(move |ui| editor::draw(ui, &params, &output))
    }

    /// Audio is about to start: the sample rate and block size are known.
    fn activate(
        &mut self,
        layout: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.engine.activate(layout, config, context)
    }

    /// Playback starts over (the user pressed stop, or moved the playhead).
    fn reset(&mut self) {
        self.engine.reset();
    }

    /// One block of audio. Runs on the audio thread.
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

// How the plugin presents itself as a CLAP plugin...
impl ClapPlugin for Gain {
    /// Identifies the plugin to CLAP hosts. Never change it once people use your plugin:
    /// their projects find it by this id.
    const CLAP_ID: &'static str = "com.your-name.starter-gain";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Makes the signal louder or quieter");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Utility];
}

// ...and as a VST3 plugin.
impl Vst3Plugin for Gain {
    /// Identifies the plugin to VST3 hosts: exactly 16 bytes, unlike any other plugin's.
    /// Never change it once people use your plugin.
    const VST3_CLASS_ID: [u8; 16] = *b"StarterKitGain01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(Gain);
nice_export_vst3!(Gain);
