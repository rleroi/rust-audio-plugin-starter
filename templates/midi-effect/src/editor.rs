//! The window: one function that draws everything, called again for every frame.
//!
//! `ui-kit` has the widgets (knobs, switches, selectors, meters, screens for curves and
//! waveforms); `plugin_kit::widgets` connects them to parameters.

use crate::params::TemplateMidiEffectParams;
use egui::Ui;
use plugin_kit::widgets::knob;
use ui_kit::{Theme, header, row};

/// The size of the window in points: width, height. Adjust it when you add controls.
pub const SIZE: (u32, u32) = (264, 200);

pub fn draw(ui: &mut Ui, params: &TemplateMidiEffectParams) {
    let theme = Theme::of(ui.ctx());

    header(ui, "Template MIDI Effect", concat!("v", env!("CARGO_PKG_VERSION")));
    row(ui, |ui| {
        knob(&params.semitones).large().bipolar().accent(theme.tone).show(ui);
    });
}
