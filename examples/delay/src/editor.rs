//! The window: the controls, and a display with one bar for every echo.

use crate::dsp::{LONGEST_SECONDS, Settings, delay_seconds};
use crate::params::DelayParams;
use dsp_kit::Readout;
use dsp_kit::math::equal_power_mix;
use egui::{Align2, Ui};
use plugin_kit::widgets::{knob, toggle};
use ui_kit::{Canvas, Pen, Screen, Theme, header, row, section};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (590, 322);

pub fn draw(ui: &mut Ui, params: &DelayParams, seconds: &Readout) {
    let theme = Theme::of(ui.ctx());
    let settings = params.settings();

    header(ui, "Starter Delay", concat!("v", env!("CARGO_PKG_VERSION")));

    // The DSP knows the delay time in seconds, also when it follows the tempo of the song.
    // Before any audio has run it has nothing to show yet: assume 120 BPM until then.
    let delay = match seconds.get() {
        shown if shown > 0.0 => shown,
        _ => delay_seconds(settings.time, 120.0),
    };
    // Time runs from left to right, levels from the middle outwards.
    Screen::new().x_range(0.0, SHOWN_SECONDS).y_range(-1.0, 1.0).height(96.0).show(ui, |canvas| {
        draw_echoes(canvas, &settings, delay);
        // The delay time can change by itself (the tempo of the song): keep looking.
        canvas.animate();
    });

    row(ui, |ui| {
        section(ui, "Time", |ui| {
            row(ui, |ui| {
                if params.sync.value() {
                    knob(&params.note).large().accent(theme.time).show(ui);
                } else {
                    knob(&params.time).large().accent(theme.time).show(ui);
                }
                toggle(&params.sync).accent(theme.time).show(ui);
            });
        });
        section(ui, "Echoes", |ui| {
            row(ui, |ui| {
                knob(&params.feedback).accent(theme.time).show(ui);
                knob(&params.damping).accent(theme.tone).show(ui);
                toggle(&params.ping_pong).accent(theme.time).show(ui);
            });
        });
        section(ui, "Output", |ui| {
            knob(&params.mix).accent(theme.level).show(ui);
        });
    });
}

/// How much time the display shows: enough for the longest delay to still be on it.
const SHOWN_SECONDS: f32 = LONGEST_SECONDS * 1.1;

/// One line for the original sound and one for every echo, as tall as it is loud.
///
/// This is all it takes to make a display of your own: a `Screen` gives you a canvas that
/// counts in your units (here: seconds across, level up and down), and you draw on it.
fn draw_echoes(canvas: &Canvas<'_>, settings: &Settings, delay: f32) {
    let trace = canvas.theme().trace;
    let (dry_level, wet_level) = equal_power_mix(settings.mix);

    canvas.grid_y(&[0.0]);
    canvas.grid_x(&[0.5, 1.0, 1.5, 2.0]);
    for (seconds, label) in [(0.5, "0.5 s"), (1.0, "1 s"), (1.5, "1.5 s")] {
        canvas.label_x(seconds, label);
    }
    if settings.ping_pong {
        canvas.text(SHOWN_SECONDS, 1.0, Align2::RIGHT_TOP, "Left");
        canvas.text(SHOWN_SECONDS, -1.0, Align2::RIGHT_BOTTOM, "Right");
    }

    // The original sound, at time zero.
    canvas.line([(0.0, -dry_level), (0.0, dry_level)], Pen::ghost().width(3.0));

    // Every echo loses some treble: the lower the damping frequency, the faster they dim
    // on the display too.
    let dulling = (settings.damping_hz / 20_000.0).clamp(0.0, 1.0).powf(0.08);
    let (mut level, mut brightness) = (wet_level, 1.0);
    let mut echo = 1;
    while level > 0.01 && echo as f32 * delay < SHOWN_SECONDS {
        // Straight echoes come from both sides: the line goes up and down. In ping-pong
        // the odd ones are on the left (up), the even ones on the right (down).
        let (down, up) = match (settings.ping_pong, echo % 2 == 1) {
            (false, _) => (-level, level),
            (true, true) => (0.0, level),
            (true, false) => (-level, 0.0),
        };
        let time = echo as f32 * delay;
        let pen = Pen::trace().width(3.0).color(trace.gamma_multiply(f32::max(brightness, 0.35)));
        canvas.line([(time, down), (time, up)], pen);

        level *= settings.feedback;
        brightness *= dulling;
        echo += 1;
    }
}
