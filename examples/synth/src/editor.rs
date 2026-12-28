//! The window: presets, the wave and the envelope to look at, the controls, and a keyboard.

use crate::params::{LONGEST_MS, SynthParams};
use dsp_kit::keys::HeldKeys;
use egui::Ui;
use plugin_kit::widgets::{apply_value_edit, dropdown, knob, output_meter};
use plugin_kit::{OutputLevel, Presets};
use ui_kit::{EnvelopeView, Keyboard, ShapeView, Theme, header, row, section};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (960, 474);

/// The presets that ship with the plugin: a name, and a file from the `presets` folder.
///
/// To add one: make the sound, choose "Save as" in the window, and copy the file from your
/// preset folder (see `plugin_kit::presets` for where that is) to `presets/`.
pub const FACTORY_PRESETS: &[(&str, &str)] = &[
    ("Init", include_str!("../presets/init.json")),
    ("Soft pad", include_str!("../presets/soft-pad.json")),
    ("Pluck", include_str!("../presets/pluck.json")),
    ("Hollow bass", include_str!("../presets/hollow-bass.json")),
    ("Whistle lead", include_str!("../presets/whistle-lead.json")),
];

/// What the window remembers between frames.
pub struct View {
    presets: Presets,
    /// The keys this window holds down: the DSP plays them.
    keyboard: HeldKeys,
    /// The keys that are sounding, whoever plays them.
    sounding: HeldKeys,
}

impl View {
    pub fn new(keyboard: HeldKeys, sounding: HeldKeys) -> Self {
        let presets = Presets::new("Starter Synth").with_factory(FACTORY_PRESETS);
        Self { presets, keyboard, sounding }
    }

    pub fn draw(&mut self, ui: &mut Ui, params: &SynthParams, output: &OutputLevel) {
        let theme = Theme::of(ui.ctx());

        header(ui, "Starter Synth", concat!("v", env!("CARGO_PKG_VERSION")));
        self.presets.show(ui);

        row(ui, |ui| {
            // Two rounds of the oscillator's wave.
            let waveform = params.wave.value().waveform();
            ShapeView::new(|phase| waveform.value_at(phase))
                .cycles(2.0)
                .width(250.0)
                .height(110.0)
                .show(ui);

            // The envelope, with handles: dragging one moves the parameter behind it.
            let seconds = |param: &nice_plug::prelude::FloatParam| param.value() * 0.001;
            let envelope = EnvelopeView::new(
                seconds(&params.attack),
                seconds(&params.decay),
                params.sustain.value(),
                seconds(&params.release),
            )
            .longest_time(LONGEST_MS * 0.001)
            .height(110.0)
            .show(ui);
            apply_value_edit(ui, &params.attack, envelope.attack.map(|seconds| seconds * 1000.0));
            apply_value_edit(ui, &params.decay, envelope.decay.map(|seconds| seconds * 1000.0));
            apply_value_edit(ui, &params.sustain, envelope.sustain);
            apply_value_edit(ui, &params.release, envelope.release.map(|seconds| seconds * 1000.0));
        });

        row(ui, |ui| {
            section(ui, "Oscillator", |ui| {
                row(ui, |ui| {
                    dropdown(&params.wave).width(100.0).show(ui);
                });
            });
            section(ui, "Filter", |ui| {
                row(ui, |ui| {
                    knob(&params.cutoff).large().accent(theme.tone).show(ui);
                    knob(&params.resonance).accent(theme.tone).show(ui);
                    knob(&params.envelope_amount).bipolar().accent(theme.tone).show(ui);
                });
            });
            section(ui, "Envelope", |ui| {
                row(ui, |ui| {
                    knob(&params.attack).accent(theme.time).show(ui);
                    knob(&params.decay).accent(theme.time).show(ui);
                    knob(&params.sustain).accent(theme.level).show(ui);
                    knob(&params.release).accent(theme.time).show(ui);
                });
            });
            // The bend range has no knob: it is set once, and the host's own list of
            // parameters is good enough for that.
            section(ui, "Output", |ui| {
                row(ui, |ui| {
                    knob(&params.volume).accent(theme.level).show(ui);
                    output_meter(output).label("Peak").show(ui);
                });
            });
        });

        // Four octaves from C2. Lit keys are sounding: from here, from the host, or from a
        // MIDI keyboard.
        let sounding = &self.sounding;
        let keys = Keyboard::new(36..=84).lit(|key| sounding.is_down(key)).height(72.0).show(ui);
        if let Some(key) = keys.released {
            self.keyboard.set(key, false);
        }
        if let Some(key) = keys.pressed {
            self.keyboard.set(key, true);
        }
    }
}
