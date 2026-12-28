//! The window: a spectrum, an oscilloscope and two controls.
//!
//! The spectrum is worked out *here*, on the GUI thread. An FFT is real work, and the audio
//! thread has none to spare; the screen, on the other hand, only needs a new picture some
//! 60 times per second.

use crate::dsp::SCOPE_SAMPLES;
use crate::params::AnalyzerParams;
use dsp_kit::spectrum::SpectrumAnalyzer;
use dsp_kit::{Readout, Scope};
use egui::Ui;
use plugin_kit::widgets::{selector, toggle};
use ui_kit::{Pen, Screen, Theme, header, row, section};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (640, 410);

/// The lowest and highest level on the display, in dB.
const RANGE_DB: (f32, f32) = (-96.0, 6.0);
/// How fast the line of the highest levels falls back, in dB per second.
const HELD_FALL_DB_PER_SECOND: f32 = 6.0;
/// How many samples the oscilloscope shows: some 20 milliseconds.
const WAVE_SAMPLES: usize = 1024;

/// What the editor remembers from one frame to the next.
///
/// An editor that only shows parameters needs no memory: it is one `draw` function. This
/// one has work in progress to keep, so it is a struct with a `draw` method.
pub struct View {
    scope: Scope,
    sample_rate: Readout,
    analyzer: SpectrumAnalyzer,
    /// The highest level each frequency has had lately.
    held_db: Vec<f32>,
    /// The latest stretch of sound, for the oscilloscope: twice what it shows, so that
    /// there is room to choose where to start (see [`steady_start`]).
    wave: Vec<f32>,
}

impl View {
    /// Called once, when the plugin is created. Allocating is fine here.
    pub fn new(scope: Scope, sample_rate: Readout) -> Self {
        let analyzer = SpectrumAnalyzer::new(SCOPE_SAMPLES);
        let held_db = vec![SpectrumAnalyzer::FLOOR_DB; analyzer.levels_db().len()];
        Self { scope, sample_rate, analyzer, held_db, wave: vec![0.0; 2 * WAVE_SAMPLES] }
    }

    pub fn draw(&mut self, ui: &mut Ui, params: &AnalyzerParams) {
        let theme = Theme::of(ui.ctx());
        let frame_seconds = ui.input(|input| input.stable_dt).min(0.1);
        // Before the host has started the audio there is no sample rate yet.
        let sample_rate = match self.sample_rate.get() {
            known if known > 0.0 => known,
            _ => 48_000.0,
        };

        // Look at the sound, unless the display is frozen.
        if !params.freeze.value() {
            self.analyzer.set_fall_speed(params.speed.value().fall_db_per_second());
            let levels_db = self.analyzer.analyze(&self.scope, frame_seconds);
            for (held, level) in self.held_db.iter_mut().zip(levels_db) {
                *held = level.max(*held - HELD_FALL_DB_PER_SECOND * frame_seconds);
            }
            self.scope.read_latest(&mut self.wave);
        }

        header(ui, "Starter Analyzer", concat!("v", env!("CARGO_PKG_VERSION")));

        let (lowest, highest) = RANGE_DB;
        Screen::new().x_log(20.0, 20_000.0).y_range(lowest, highest).height(200.0).show(
            ui,
            |canvas| {
                canvas.frequency_grid();
                for level in [-72.0, -48.0, -24.0, 0.0] {
                    canvas.grid_y(&[level]);
                    canvas.label_y(level, &format!("{level:.0}"));
                }
                // Faint: the highest levels of the last seconds. Bright: the levels now.
                canvas.spectrum(&self.held_db, sample_rate, Pen::ghost());
                canvas.spectrum(
                    self.analyzer.levels_db(),
                    sample_rate,
                    Pen::trace().fill_to(lowest),
                );
                // The picture changes by itself, so keep drawing.
                canvas.animate();
            },
        );

        row(ui, |ui| {
            section(ui, "Wave", |ui| {
                Screen::new().y_range(-1.0, 1.0).height(96.0).width(340.0).show(ui, |canvas| {
                    canvas.grid_y(&[0.0]);
                    let start = steady_start(&self.wave[..WAVE_SAMPLES]);
                    let shown = &self.wave[start..start + WAVE_SAMPLES];
                    canvas.waveform(shown, Pen::trace().no_glow());
                });
            });
            section(ui, "Display", |ui| {
                row(ui, |ui| {
                    selector(&params.speed).show(ui);
                    toggle(&params.freeze).accent(theme.motion).show(ui);
                });
            });
        });
    }
}

/// Where to start drawing the wave, so that a steady tone stands still on the screen instead
/// of sliding sideways: at the first place where it goes up through zero.
///
/// (An oscilloscope calls this its trigger.)
fn steady_start(samples: &[f32]) -> usize {
    let upward = |pair: &[f32]| pair[0] <= 0.0 && pair[1] > 0.0;
    samples.windows(2).position(upward).map_or(0, |index| index + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_is_drawn_from_where_it_goes_up_through_zero() {
        assert_eq!(steady_start(&[0.5, 0.2, -0.1, -0.3, 0.1, 0.4]), 4);
        assert_eq!(steady_start(&[0.0, 0.3, 0.1]), 1);
    }

    #[test]
    fn without_such_a_place_the_wave_is_drawn_from_the_start() {
        assert_eq!(steady_start(&[0.0; 8]), 0);
        assert_eq!(steady_start(&[0.5, 0.4, 0.3]), 0);
        assert_eq!(steady_start(&[]), 0);
    }
}
