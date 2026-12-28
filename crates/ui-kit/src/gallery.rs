//! Every widget of this crate on one page: to look at, to play with, and to copy from.
//!
//! The gallery is plain egui code with plain variables behind it (no plugin, no parameters),
//! which makes it the shortest way to see how each widget is used.

use crate::{
    Dropdown, EnvelopeView, Knob, LevelMeter, Movement, Pen, Screen, Selector, ShapeView, Slider,
    Theme, Toggle, WaveformView, XyPad, column, header, row, sample_ranges, section,
};
use egui::Ui;
use std::f32::consts::TAU;

const SHAPES: [&str; 5] = ["Sine", "Triangle", "Saw", "Square", "Random"];
const FILTERS: [&str; 3] = ["Low", "Band", "High"];

/// The state behind the gallery: one plain variable per control.
#[derive(Debug, Clone)]
pub struct Gallery {
    gain: f32,
    cutoff: f32,
    resonance: f32,
    pan: f32,
    voices: f32,
    mix: f32,
    width: f32,
    send: f32,
    level: f32,
    sync: bool,
    shape: usize,
    filter: usize,
    lfo_depth: f32,
    envelope: [f32; 4],
    pad: (f32, f32),
    /// A made-up recording, reduced to what the waveform display needs.
    recording: Vec<(f32, f32)>,
}

impl Default for Gallery {
    fn default() -> Self {
        // Three plucked notes, standing in for a real recording.
        let samples: Vec<f32> = (0..96_000)
            .map(|n| {
                let seconds = n as f32 / 48_000.0;
                [(0.0, 660.0, 1.0), (0.55, 880.0, 0.7), (1.05, 990.0, 0.85)]
                    .iter()
                    .filter(|(start, _, _)| seconds >= *start)
                    .map(|(start, hz, level)| {
                        let since = seconds - start;
                        let pluck = (-4.0 * since).exp() * (1.0 - (-400.0 * since).exp());
                        level
                            * pluck
                            * ((since * hz * TAU).sin() + 0.3 * (since * hz * 2.0 * TAU).sin())
                    })
                    .sum::<f32>()
                    * 0.75
            })
            .collect();
        Self {
            gain: 0.62,
            cutoff: 0.45,
            resonance: 0.3,
            pan: 0.35,
            voices: 0.5,
            mix: 0.5,
            width: 0.7,
            send: 0.25,
            level: 0.8,
            sync: true,
            shape: 0,
            filter: 0,
            lfo_depth: 0.25,
            envelope: [0.02, 0.35, 0.6, 0.5],
            pad: (0.45, 0.3),
            recording: sample_ranges(&samples, 600),
        }
    }
}

impl Gallery {
    /// Draw the gallery. It needs about 770 by 610 points.
    pub fn show(&mut self, ui: &mut Ui) {
        let theme = Theme::of(ui.ctx());
        let time = ui.input(|input| input.time) as f32;
        let lfo_phase = (time * 0.5).fract();
        let lfo_now = lfo_shape(self.shape, lfo_phase);

        header(ui, "Widget gallery", "ui-kit");

        row(ui, |ui| {
            section(ui, "Knobs", |ui| {
                row(ui, |ui| {
                    let gain_text = format!("{:+.1} dB", self.gain * 48.0 - 36.0);
                    Knob::new(self.gain)
                        .label("Gain")
                        .value_text(&gain_text)
                        .default_value(0.75)
                        .accent(theme.level)
                        .show(ui)
                        .apply_to(&mut self.gain, 0.75);

                    // The big one, with what modulates it shown around the ring.
                    let cutoff_text = format!("{:.0} Hz", 20.0 * 1000.0_f32.powf(self.cutoff));
                    Knob::new(self.cutoff)
                        .large()
                        .label("Cutoff")
                        .value_text(&cutoff_text)
                        .default_value(0.5)
                        .accent(theme.tone)
                        .modulation(self.lfo_depth, theme.motion)
                        .modulation(-0.12, theme.time)
                        .modulated_value(self.cutoff + self.lfo_depth * (0.5 + 0.5 * lfo_now))
                        .show(ui)
                        .apply_to(&mut self.cutoff, 0.5);

                    let pan_text = pan_text(self.pan);
                    Knob::new(self.pan)
                        .label("Pan")
                        .value_text(&pan_text)
                        .default_value(0.5)
                        .bipolar()
                        .show(ui)
                        .apply_to(&mut self.pan, 0.5);

                    let voices_text = format!("{}", 1 + (self.voices * 7.0).round() as usize);
                    Knob::new(self.voices)
                        .small()
                        .label("Voices")
                        .value_text(&voices_text)
                        .stepped(8)
                        .show(ui)
                        .apply_to(&mut self.voices, 0.5);
                });
            });

            section(ui, "Switches and choices", |ui| {
                row(ui, |ui| {
                    Toggle::new(self.sync)
                        .label("Sync")
                        .accent(theme.time)
                        .show(ui)
                        .apply_to_bool(&mut self.sync, true);
                    Selector::new(self.filter, &FILTERS)
                        .label("Filter")
                        .show(ui)
                        .apply_to_index(&mut self.filter, FILTERS.len());
                    Dropdown::new(self.shape, &SHAPES)
                        .label("LFO shape")
                        .show(ui)
                        .apply_to_index(&mut self.shape, SHAPES.len());
                });
            });
        });

        row(ui, |ui| {
            section(ui, "Sliders", |ui| {
                row(ui, |ui| {
                    column(ui, |ui| {
                        Slider::new(self.mix)
                            .label("Mix")
                            .default_value(0.5)
                            .show(ui)
                            .apply_to(&mut self.mix, 0.5);
                        let width_text = format!("{:+.0} %", self.width * 200.0 - 100.0);
                        Slider::new(self.width)
                            .label("Stereo width")
                            .value_text(&width_text)
                            .bipolar()
                            .accent(theme.motion)
                            .default_value(0.5)
                            .show(ui)
                            .apply_to(&mut self.width, 0.5);
                    });
                    Slider::new(self.send)
                        .vertical()
                        .label("Send")
                        .accent(theme.time)
                        .show(ui)
                        .apply_to(&mut self.send, 0.25);
                    let level_text = format!("{:+.1} dB", self.level * 66.0 - 60.0);
                    Slider::new(self.level)
                        .vertical()
                        .label("Level")
                        .value_text(&level_text)
                        .default_value(0.909)
                        .accent(theme.level)
                        .show(ui)
                        .apply_to(&mut self.level, 0.909);
                });
            });

            section(ui, "Meters", |ui| {
                row(ui, |ui| {
                    // Stand-ins for the levels a processor would report.
                    let beat = (time * 2.0).fract();
                    let hit = (-6.0 * beat).exp() * self.level * 1.3;
                    let left = hit * (0.8 + 0.2 * (time * 3.1).sin());
                    let right = hit * (0.8 + 0.2 * (time * 2.3).cos());
                    LevelMeter::new(&[left, right]).label("Output").show(ui);
                    LevelMeter::gain_reduction(14.0 * hit.min(1.0)).label("Reduction").show(ui);
                });
            });

            section(ui, "Pad", |ui| {
                XyPad::new(self.pad.0, self.pad.1)
                    .labels("Cutoff", "Resonance")
                    .size(142.0)
                    .show(ui)
                    .apply_to(&mut self.pad.0, &mut self.pad.1, (0.5, 0.5));
            });
        });

        row(ui, |ui| {
            section(ui, "Envelope", |ui| {
                let [attack, decay, sustain, release] = &mut self.envelope;
                let edits =
                    EnvelopeView::new(*attack, *decay, *sustain, *release).width(258.0).show(ui);
                edits.attack.apply_to(attack, 0.02);
                edits.decay.apply_to(decay, 0.35);
                edits.sustain.apply_to(sustain, 0.6);
                edits.release.apply_to(release, 0.5);
            });

            section(ui, "LFO", |ui| {
                let shape = self.shape;
                ShapeView::new(|phase| lfo_shape(shape, phase))
                    .cycles(2.0)
                    .phase(Some(lfo_phase))
                    .width(190.0)
                    .height(96.0)
                    .show(ui);
            });

            // A display of your own takes a screen and a few lines: here, the response of
            // the filter, with a handle on the cutoff frequency.
            section(ui, "Your own display", |ui| {
                let (cutoff, resonance) = (20.0 * 1000.0_f32.powf(self.cutoff), self.resonance);
                let moved = Screen::new()
                    .x_log(20.0, 20_000.0)
                    .y_range(-30.0, 18.0)
                    .width(222.0)
                    .show(ui, |canvas| {
                        canvas.grid_x(&[100.0, 1_000.0, 10_000.0]);
                        canvas.grid_y(&[-18.0, 0.0]);
                        canvas.label_x(100.0, "100");
                        canvas.label_x(1_000.0, "1k");
                        canvas.label_x(10_000.0, "10k");
                        let response = |hz: f32| low_pass_db(hz, cutoff, resonance);
                        canvas.plot(response, Pen::trace().fill_to(-30.0));
                        canvas.handle("cutoff", cutoff, response(cutoff), Movement::Free)
                    });
                if let Some(hz) = moved.x.new_value {
                    self.cutoff = ((hz / 20.0).ln() / 1000.0_f32.ln()).clamp(0.0, 1.0);
                }
                if let Some(peak_db) = moved.y.new_value {
                    self.resonance = (peak_db / 18.0).clamp(0.0, 1.0);
                }
            });
        });

        section(ui, "Waveform", |ui| {
            let playhead = (time * 0.2).fract();
            WaveformView::new(&self.recording)
                .playhead(Some(playhead))
                .region(Some((0.08, 0.42)))
                .height(72.0)
                .show(ui);
        });
    }
}

fn lfo_shape(shape: usize, phase: f32) -> f32 {
    match shape {
        0 => (phase * TAU).sin(),
        1 => 1.0 - 4.0 * (phase - 0.5).abs(),
        2 => 2.0 * phase - 1.0,
        3 => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        // "Random": eight steps that look arbitrary but are the same every cycle.
        _ => ((phase.min(0.999) * 8.0).floor() * 2.4).sin(),
    }
}

/// The level, in dB, that a resonant low-pass filter lets through at `hz`.
fn low_pass_db(hz: f32, cutoff: f32, resonance: f32) -> f32 {
    let ratio = hz / cutoff;
    let damping = 1.0 / 10.0_f32.powf(resonance * 18.0 / 20.0);
    let magnitude = 1.0 / ((1.0 - ratio * ratio).powi(2) + (damping * ratio).powi(2)).sqrt();
    20.0 * magnitude.max(1e-6).log10()
}

fn pan_text(pan: f32) -> String {
    let percent = ((pan - 0.5) * 200.0).round();
    if percent == 0.0 {
        "Centre".to_owned()
    } else if percent < 0.0 {
        format!("{:.0} L", -percent)
    } else {
        format!("{percent:.0} R")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;

    #[test]
    fn the_gallery_draws_in_both_themes_without_touching_its_values() {
        for theme in [Theme::aluminium(), Theme::graphite()] {
            let mut stage = Stage::new();
            theme.apply(stage.ctx());
            let mut gallery = Gallery::default();
            let before = format!("{gallery:?}");
            for _ in 0..5 {
                stage.frame(|ui| gallery.show(ui));
            }
            assert_eq!(format!("{gallery:?}"), before);
        }
    }

    #[test]
    fn the_filter_curve_peaks_at_the_cutoff_by_the_resonance() {
        assert!(low_pass_db(20.0, 1_000.0, 0.0).abs() < 0.1, "flat far below the cutoff");
        assert!((low_pass_db(1_000.0, 1_000.0, 0.5) - 9.0).abs() < 0.1);
        assert!(low_pass_db(10_000.0, 1_000.0, 0.0) < -35.0, "12 dB per octave above it");
    }
}
