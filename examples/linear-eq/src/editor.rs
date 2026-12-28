//! The window: the curve of the equalizer with a handle on every band, and the knobs of one
//! band at a time. The same window as that of `examples/eq`.
//!
//! Like the analyzer, this editor remembers things between frames, and so it is a struct.

use crate::dsp::{BANDS, Band, SCOPE_SAMPLES, response_db};
use crate::params::{BAND_NAMES, LinearEqParams};
use dsp_kit::spectrum::SpectrumAnalyzer;
use dsp_kit::{Readout, Scope};
use egui::{Align2, FontId, Stroke, Ui, vec2};
use plugin_kit::OutputLevel;
use plugin_kit::widgets::{apply_value_edit, knob, output_meter};
use ui_kit::theme::text;
use ui_kit::{Canvas, Movement, Pen, Screen, Selector, Theme, header, row, section};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (620, 456);

/// The gain at the top and the bottom edge of the display, in dB. A little more than a band
/// can do, so that a handle is never stuck against the edge.
const SHOWN_DB: f32 = 24.0;
/// The levels at the bottom and the top edge for the spectrum behind the curve, in dB.
const SPECTRUM_DB: (f32, f32) = (-90.0, 6.0);

/// What the editor remembers from one frame to the next.
pub struct View {
    scope: Scope,
    sample_rate: Readout,
    analyzer: SpectrumAnalyzer,
    /// The band whose knobs are shown.
    ///
    /// This is the editor's own business. It is not a parameter: the host does not save it,
    /// and the DSP never hears of it.
    selected: usize,
}

impl View {
    /// Called once, when the plugin is created. Allocating is fine here.
    pub fn new(scope: Scope, sample_rate: Readout) -> Self {
        let analyzer = SpectrumAnalyzer::new(SCOPE_SAMPLES).fall_speed(48.0);
        Self { scope, sample_rate, analyzer, selected: 0 }
    }

    pub fn draw(&mut self, ui: &mut Ui, params: &LinearEqParams, output: &OutputLevel) {
        let theme = Theme::of(ui.ctx());
        // Before the host has started the audio there is no sample rate yet.
        let sample_rate = match self.sample_rate.get() {
            known if known > 0.0 => known,
            _ => 48_000.0,
        };
        let frame_seconds = ui.input(|input| input.stable_dt).min(0.1);
        let levels_db = self.analyzer.analyze(&self.scope, frame_seconds);

        // The same bands and the same curve that the DSP hands to its filter.
        let bands = params.bands();
        let filters = bands.map(|band| band.filter(sample_rate));

        header(ui, "Starter Linear EQ", concat!("v", env!("CARGO_PKG_VERSION")));

        Screen::new().x_log(20.0, 20_000.0).y_range(-SHOWN_DB, SHOWN_DB).height(220.0).show(
            ui,
            |canvas| {
                canvas.frequency_grid();
                for (db, label) in [(-12.0, "-12"), (0.0, "0"), (12.0, "+12")] {
                    canvas.grid_y(&[db]);
                    canvas.label_y(db, label);
                }

                // Behind everything: the sound that comes out. Its levels are on a scale of
                // their own, as they have nothing to do with the gains of the curve.
                canvas.with_y_range(SPECTRUM_DB.0, SPECTRUM_DB.1, |canvas| {
                    // Quieter than the usual ghost line: it must not compete with the curve.
                    let color = canvas.theme().screen_text.gamma_multiply(0.25);
                    let pen = Pen::ghost().color(color).fill_to(SPECTRUM_DB.0);
                    canvas.spectrum(levels_db, sample_rate, pen);
                });

                // Faintly: what the selected band does by itself. Bright: all bands together.
                let alone = filters[self.selected];
                canvas.plot(|hz| alone.gain_db_at(hz, sample_rate), Pen::ghost());
                canvas.plot(|hz| response_db(&filters, hz, sample_rate), Pen::trace().fill_to(0.0));

                // A handle on every band: sideways is its frequency, up and down its gain.
                for (index, band) in bands.iter().enumerate() {
                    mark_band(canvas, band, index + 1, index == self.selected);
                    let (hz, db) = (band.frequency_hz, band.gain_db);
                    let handle = canvas.handle(("band", index), hz, db, Movement::Free);
                    apply_value_edit(canvas.ui(), &params.bands[index].frequency, handle.x);
                    apply_value_edit(canvas.ui(), &params.bands[index].gain, handle.y);
                    if handle.response.is_pointer_button_down_on() {
                        self.selected = index;
                    }
                }
                // The spectrum changes by itself, so keep drawing.
                canvas.animate();
            },
        );

        row(ui, |ui| {
            section(ui, "Band", |ui| {
                row(ui, |ui| {
                    Selector::new(self.selected, &["1", "2", "3", "4"])
                        .label(BAND_NAMES[self.selected])
                        .show(ui)
                        .apply_to_index(&mut self.selected, BANDS);

                    // The same three knobs show whichever band is selected. Their names in
                    // the host say which band they are of; here that would only be noise.
                    let band = &params.bands[self.selected];
                    knob(&band.frequency).label("Frequency").accent(theme.tone).show(ui);
                    knob(&band.gain).label("Gain").large().bipolar().accent(theme.level).show(ui);
                    knob(&band.q).label("Q").show(ui);
                });
            });
            section(ui, "Output", |ui| {
                row(ui, |ui| {
                    knob(&params.output).label("Level").bipolar().accent(theme.level).show(ui);
                    output_meter(output).label("Peak").show(ui);
                });
            });
        });
    }
}

/// Write the number of a band above its handle, and put a ring around the selected one.
///
/// A [`Canvas`] has methods for the usual things. For everything else there is
/// `canvas.painter()`, the painter of egui itself, and `canvas.to_pixels` to find out where
/// on the screen a value is.
fn mark_band(canvas: &Canvas<'_>, band: &Band, number: usize, selected: bool) {
    let theme = canvas.theme();
    let center = canvas.to_pixels(band.frequency_hz, band.gain_db);
    if selected {
        canvas.painter().circle_stroke(center, 9.0, Stroke::new(1.0, theme.trace));
    }
    canvas.painter().text(
        center - vec2(0.0, 11.0),
        Align2::CENTER_BOTTOM,
        number,
        FontId::proportional(text::SMALL),
        theme.screen_text,
    );
}
