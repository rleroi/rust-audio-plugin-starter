//! The window: the controls, and a keyboard to click on.
//!
//! `ui-kit` has the widgets (knobs, switches, selectors, meters, screens for curves and
//! waveforms); `plugin_kit::widgets` connects them to parameters.

use crate::params::TemplateInstrumentParams;
use dsp_kit::keys::HeldKeys;
use egui::Ui;
use plugin_kit::OutputLevel;
use plugin_kit::widgets::{knob, output_meter};
use ui_kit::{Keyboard, Theme, header, row};

/// The size of the window in points: width, height. Adjust it when you add controls.
pub const SIZE: (u32, u32) = (420, 300);

/// What the window shares with the DSP: all of it without locks.
pub struct View {
    /// The keys this window holds down: the DSP plays them.
    keyboard: HeldKeys,
    /// The keys that are sounding, whoever plays them.
    sounding: HeldKeys,
}

impl View {
    pub fn new(keyboard: HeldKeys, sounding: HeldKeys) -> Self {
        Self { keyboard, sounding }
    }

    pub fn draw(&mut self, ui: &mut Ui, params: &TemplateInstrumentParams, output: &OutputLevel) {
        let theme = Theme::of(ui.ctx());

        header(ui, "Template Instrument", concat!("v", env!("CARGO_PKG_VERSION")));
        row(ui, |ui| {
            knob(&params.attack).accent(theme.time).show(ui);
            knob(&params.release).accent(theme.time).show(ui);
            knob(&params.volume).large().accent(theme.level).show(ui);
            output_meter(output).show(ui);
        });

        // Three octaves from C3. Lit keys are sounding.
        let sounding = &self.sounding;
        let keys = Keyboard::new(48..=84).lit(|key| sounding.is_down(key)).height(64.0).show(ui);
        if let Some(key) = keys.released {
            self.keyboard.set(key, false);
        }
        if let Some(key) = keys.pressed {
            self.keyboard.set(key, true);
        }
    }
}
