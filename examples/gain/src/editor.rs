//! The window.
//!
//! One function that draws everything, called again for every frame. It only reads: the
//! parameters, and the output level that the audio thread reports. Moving a control tells the
//! host, the host changes the parameter, and the next frame shows the new value.

use crate::params::GainParams;
use egui::Ui;
use plugin_kit::OutputLevel;
use plugin_kit::widgets::{knob, output_meter, toggle};
use ui_kit::{Theme, header, row};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (264, 212);

pub fn draw(ui: &mut Ui, params: &GainParams, output: &OutputLevel) {
    let theme = Theme::of(ui.ctx());

    header(ui, "Starter Gain", concat!("v", env!("CARGO_PKG_VERSION")));
    row(ui, |ui| {
        // `bipolar`: 0 dB is in the middle, and the ring lights up from there in either
        // direction. `accent`: the theme's colour for everything that sets a level.
        knob(&params.gain).large().bipolar().accent(theme.level).show(ui);
        toggle(&params.bypass).show(ui);
        output_meter(output).show(ui);
    });
}
