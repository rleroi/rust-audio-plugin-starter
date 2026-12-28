//! The window: the controls, and a display of what the LFO does to the volume.

use crate::dsp::gain_at;
use crate::params::TremoloParams;
use dsp_kit::Readout;
use egui::Ui;
use plugin_kit::widgets::{knob, selector, toggle};
use ui_kit::{ShapeView, Theme, header, row, section};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (504, 318);

pub fn draw(ui: &mut Ui, params: &TremoloParams, phase: &Readout) {
    let theme = Theme::of(ui.ctx());
    let synced = params.sync.value();

    header(ui, "Starter Tremolo", concat!("v", env!("CARGO_PKG_VERSION")));

    // The volume over two rounds of the LFO, drawn with the same function the DSP uses.
    // The dot is where the LFO is right now.
    let shape = params.shape.value().lfo_shape();
    let depth = params.depth.value();
    ShapeView::new(|phase| gain_at(shape.value_at(phase), depth))
        .unipolar()
        .cycles(2.0)
        .phase(Some(phase.get()))
        .height(92.0)
        .show(ui);

    row(ui, |ui| {
        section(ui, "Speed", |ui| {
            row(ui, |ui| {
                // One knob position, two parameters: which one shows depends on the switch.
                if synced {
                    knob(&params.note).large().accent(theme.motion).show(ui);
                } else {
                    knob(&params.rate).large().accent(theme.motion).show(ui);
                }
                toggle(&params.sync).accent(theme.motion).show(ui);
            });
        });
        section(ui, "Sound", |ui| {
            row(ui, |ui| {
                knob(&params.depth).large().accent(theme.level).show(ui);
                selector(&params.shape).show(ui);
            });
        });
    });
}
