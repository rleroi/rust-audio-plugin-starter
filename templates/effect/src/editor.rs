//! The window: one function that draws everything, called again for every frame.
//!
//! `ui-kit` has the widgets (knobs, switches, selectors, meters, screens for curves and
//! waveforms); `plugin_kit::widgets` connects them to parameters.

use crate::params::TemplateEffectParams;
use egui::Ui;
use plugin_kit::OutputLevel;
use plugin_kit::widgets::{knob, output_meter, toggle};
use ui_kit::{Theme, header, row};

/// The size of the window in points: width, height. Adjust it when you add controls.
pub const SIZE: (u32, u32) = (264, 212);

pub fn draw(ui: &mut Ui, params: &TemplateEffectParams, output: &OutputLevel) {
    let theme = Theme::of(ui.ctx());

    header(ui, "Template Effect", concat!("v", env!("CARGO_PKG_VERSION")));
    row(ui, |ui| {
        knob(&params.gain).large().bipolar().accent(theme.level).show(ui);
        toggle(&params.bypass).show(ui);
        output_meter(output).show(ui);
    });
}
