//! The window: the curve of the compressor, what it did in the last seconds, and the knobs.
//!
//! One function that draws everything, called again for every frame. It reads the
//! parameters, and what the audio thread reports: the level it measured and how far it
//! turned the sound down.

use crate::params::CompressorParams;
use dsp_kit::Meter;
use dsp_kit::math::gain_to_db;
use egui::Ui;
use plugin_kit::widgets::{apply_value_edit, knob, toggle};
use ui_kit::{LevelMeter, Movement, Pen, Screen, Theme, header, row, section};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (784, 440);

/// The quietest level on the displays, in dB.
const LOWEST_DB: f32 = -60.0;
/// The most reduction the history can show, in dB.
const MOST_REDUCTION_DB: f32 = 24.0;
/// How many seconds the history looks back.
const HISTORY_SECONDS: f32 = 5.0;
/// Where the displays have their grid lines, in dB.
const GRID_DB: [f32; 4] = [-48.0, -36.0, -24.0, -12.0];

pub fn draw(ui: &mut Ui, params: &CompressorParams, level: &Meter, reduction: &Meter) {
    let theme = Theme::of(ui.ctx());
    // The same curve as the DSP uses.
    let curve = params.curve();
    // What the DSP has measured since the previous frame.
    let level_db = gain_to_db(level.take()).max(LOWEST_DB);
    let reduction_db = reduction.take();

    header(ui, "Starter Compressor", concat!("v", env!("CARGO_PKG_VERSION")));

    row(ui, |ui| {
        // Left, what the compressor does to each level: the level that goes in from left to
        // right, the level that comes out from bottom to top.
        let screen = Screen::new().x_range(LOWEST_DB, 0.0).y_range(LOWEST_DB, 0.0);
        screen.width(190.0).height(190.0).show(ui, |canvas| {
            canvas.grid_x(&GRID_DB);
            canvas.grid_y(&GRID_DB);
            // Without a compressor, what goes in comes out: the diagonal.
            canvas.line([(LOWEST_DB, LOWEST_DB), (0.0, 0.0)], Pen::ghost());
            canvas.plot(|db| curve.output_db(db), Pen::trace());

            // Where on the curve the sound is right now.
            let shown_db = canvas.falling("level", level_db, 60.0);
            if shown_db > LOWEST_DB {
                canvas.dot(shown_db, curve.output_db(shown_db), Pen::trace());
            }

            // The threshold has a handle on the curve, to drag left and right.
            let (x, y) = (curve.threshold_db, curve.output_db(curve.threshold_db));
            let handle = canvas.handle("threshold", x, y, Movement::Horizontal);
            apply_value_edit(canvas.ui(), &params.threshold, handle.x);
        });

        // Right, what happened in the last seconds: the level from below, and hanging from
        // the top how far the sound was turned down.
        let screen = Screen::new().x_range(-HISTORY_SECONDS, 0.0).y_range(LOWEST_DB, 0.0);
        screen.height(190.0).show(ui, |canvas| {
            canvas.grid_y(&GRID_DB);
            canvas.history("level", level_db, Pen::ghost().fill_to(LOWEST_DB));
            canvas.hline(curve.threshold_db, Pen::ghost());
            canvas.label_y(curve.threshold_db, "Threshold");

            // A reduction is a few dB, where levels span sixty: it gets a scale of its own.
            canvas.with_y_range(-MOST_REDUCTION_DB, 0.0, |canvas| {
                canvas.history("reduction", -reduction_db, Pen::trace().fill_to(0.0));
            });
        });
    });

    row(ui, |ui| {
        section(ui, "Detector", |ui| {
            row(ui, |ui| {
                toggle(&params.sidechain).show(ui);
                toggle(&params.lookahead).show(ui);
            });
        });
        section(ui, "Curve", |ui| {
            row(ui, |ui| {
                knob(&params.threshold).large().accent(theme.level).show(ui);
                knob(&params.ratio).show(ui);
                knob(&params.knee).show(ui);
            });
        });
        section(ui, "Time", |ui| {
            row(ui, |ui| {
                knob(&params.attack).accent(theme.time).show(ui);
                knob(&params.release).accent(theme.time).show(ui);
            });
        });
        section(ui, "Output", |ui| {
            row(ui, |ui| {
                knob(&params.makeup).accent(theme.level).show(ui);
                LevelMeter::gain_reduction(reduction_db).label("Reduction").show(ui);
            });
        });
    });
}
