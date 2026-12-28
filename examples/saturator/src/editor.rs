//! The window: the controls, and a display of what the curve does to a wave.

use crate::params::SaturatorParams;
use dsp_kit::Meter;
use egui::Ui;
use plugin_kit::widgets::{knob, selector};
use std::f32::consts::TAU;
use ui_kit::{Pen, Screen, Theme, header, row, section};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (652, 334);

pub fn draw(ui: &mut Ui, params: &SaturatorParams, input_level: &Meter) {
    let theme = Theme::of(ui.ctx());
    let settings = params.settings();

    header(ui, "Starter Saturator", concat!("v", env!("CARGO_PKG_VERSION")));

    // Two rounds of a sine wave: as it goes in (faint) and as it comes out of the curve.
    Screen::new().x_range(0.0, 2.0).y_range(-1.15, 1.15).height(108.0).show(ui, |canvas| {
        // The wave is as tall as the input is loud, so you see how hard the curve is hit.
        // The level arrives from the audio thread in jumps: let it fall back calmly.
        let heard = canvas.falling("input level", input_level.take(), 1.5);
        // Without sound there is nothing to show: pretend the input is at half scale.
        let level = if heard > 0.001 { heard.min(1.0) } else { 0.5 };

        canvas.grid_y(&[-1.0, 0.0, 1.0]);
        let input = |x: f32| level * (x * TAU).sin();
        canvas.plot(input, Pen::ghost());
        // The very function the DSP uses.
        canvas.plot(|x| settings.curve.shape(input(x) * settings.drive), Pen::trace().fill_to(0.0));
        canvas.animate();
    });

    row(ui, |ui| {
        section(ui, "Saturation", |ui| {
            row(ui, |ui| {
                knob(&params.drive).large().accent(theme.level).show(ui);
                selector(&params.shape).show(ui);
            });
        });
        section(ui, "Quality", |ui| {
            selector(&params.oversampling).show(ui);
        });
        section(ui, "Output", |ui| {
            row(ui, |ui| {
                knob(&params.output).bipolar().accent(theme.level).show(ui);
                knob(&params.mix).accent(theme.level).show(ui);
            });
        });
    });
}
