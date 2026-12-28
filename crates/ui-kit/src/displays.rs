//! Ready-made displays: an envelope, a repeating shape (LFO), a waveform.
//!
//! Each of them is a short piece of code on top of [`Screen`]. Use them as they are, or read
//! them as recipes for the display your plugin needs.

use crate::control::Edit;
use crate::screen::{Movement, Pen, PositionResponse, Screen};
use egui::{Align2, Ui};

/// How wide the sustain stage is drawn, compared to a stage that takes the maximum time.
const SUSTAIN_WIDTH: f32 = 0.6;
/// How strongly the envelope's stages are curved. Zero would be straight lines.
const CURVE: f32 = 3.0;

/// The shape of an attack-decay-sustain-release envelope, with handles to drag.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::EnvelopeView;
///
/// // Times in seconds, sustain as a level from 0 to 1.
/// let (mut attack, mut decay, mut sustain, mut release) = (0.01, 0.2, 0.7, 0.4);
/// let envelope = EnvelopeView::new(attack, decay, sustain, release).show(ui);
/// envelope.attack.apply_to(&mut attack, 0.01);
/// envelope.decay.apply_to(&mut decay, 0.2);
/// envelope.sustain.apply_to(&mut sustain, 0.7);
/// envelope.release.apply_to(&mut release, 0.4);
/// # });
/// ```
#[derive(Debug, Clone, Copy)]
#[must_use = "call `.show(ui)` to draw the envelope"]
pub struct EnvelopeView {
    attack: f32,
    decay: f32,
    sustain: f32,
    release: f32,
    longest: f32,
    height: f32,
    width: Option<f32>,
}

/// What the user did to an [`EnvelopeView`] during this frame. Times are in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EnvelopeResponse {
    pub attack: Edit,
    pub decay: Edit,
    pub sustain: Edit,
    pub release: Edit,
}

impl EnvelopeView {
    /// An envelope with the given attack, decay and release times in seconds, and a sustain
    /// level from 0 to 1.
    pub fn new(attack: f32, decay: f32, sustain: f32, release: f32) -> Self {
        Self {
            attack: attack.max(0.0),
            decay: decay.max(0.0),
            sustain: sustain.clamp(0.0, 1.0),
            release: release.max(0.0),
            longest: 2.0,
            height: 96.0,
            width: None,
        }
    }

    /// The longest time, in seconds, a stage can be dragged to. Set it to the maximum of your
    /// time parameters. The default is 2 seconds.
    pub fn longest_time(mut self, seconds: f32) -> Self {
        self.longest = seconds.max(0.001);
        self
    }

    /// Height in points.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Width in points. Without it the display fills the available width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Draw the envelope and report what the user did.
    pub fn show(self, ui: &mut Ui) -> EnvelopeResponse {
        // Short times matter most, so a stage's width grows with the square root of its time:
        // 10 ms and 20 ms are still told apart on a display that goes up to seconds.
        let longest = self.longest;
        let width_of = |seconds: f32| (seconds / longest).clamp(0.0, 1.0).sqrt();
        let seconds_of = |width: f32| width.clamp(0.0, 1.0).powi(2) * longest;

        // Where each stage ends on the x axis, which is 3 stages plus the sustain wide.
        let attack_end = width_of(self.attack);
        let decay_end = attack_end + width_of(self.decay);
        let sustain_end = decay_end + SUSTAIN_WIDTH;
        let release_end = sustain_end + width_of(self.release);
        let sustain = self.sustain;

        let mut screen = Screen::new().x_range(0.0, 3.0 + SUSTAIN_WIDTH).height(self.height);
        if let Some(width) = self.width {
            screen = screen.width(width);
        }
        screen.show(ui, |canvas| {
            canvas.grid_y(&[0.0, 0.5, 1.0]);

            let mut points = Vec::with_capacity(100);
            points.extend(stage(0.0, attack_end, 0.0, 1.0));
            points.extend(stage(attack_end, decay_end, 1.0, sustain));
            points.push((sustain_end, sustain));
            points.extend(stage(sustain_end, release_end, sustain, 0.0));
            canvas.line(points, Pen::trace().fill_to(0.0));

            let attack = canvas.handle("attack", attack_end, 1.0, Movement::Horizontal);
            let decay = canvas.handle("decay", decay_end, sustain, Movement::Free);
            let release = canvas.handle("release", release_end, 0.0, Movement::Horizontal);
            EnvelopeResponse {
                attack: attack.x.map(seconds_of),
                decay: decay.x.map(|x| seconds_of(x - attack_end)),
                sustain: decay.y.map(|y| y.clamp(0.0, 1.0)),
                release: release.x.map(|x| seconds_of(x - sustain_end)),
            }
        })
    }
}

/// The points of one curved stage of an envelope, from `(from_x, from_y)` to `(to_x, to_y)`.
fn stage(from_x: f32, to_x: f32, from_y: f32, to_y: f32) -> impl Iterator<Item = (f32, f32)> {
    const STEPS: usize = 24;
    (0..=STEPS).map(move |step| {
        let progress = step as f32 / STEPS as f32;
        // Fast at first, then levelling off: how a capacitor charges, and how most analogue
        // (and analogue-style) envelopes move.
        let eased = (1.0 - (-CURVE * progress).exp()) / (1.0 - (-CURVE).exp());
        (from_x + (to_x - from_x) * progress, from_y + (to_y - from_y) * eased)
    })
}

/// A repeating shape, such as the waveform of an LFO or an oscillator, with an optional dot
/// that shows where in the cycle it is.
///
/// You describe the shape as a function of the phase: `0.0` is the start of a cycle, `1.0` the
/// end. The function is asked for the value at every pixel, so the display is exact whatever
/// its size.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::ShapeView;
///
/// let triangle = |phase: f32| 1.0 - 4.0 * (phase - 0.5).abs();
/// ShapeView::new(triangle).cycles(2.0).phase(Some(0.3)).show(ui);
/// # });
/// ```
#[derive(Debug, Clone, Copy)]
#[must_use = "call `.show(ui)` to draw the shape"]
pub struct ShapeView<F> {
    shape: F,
    cycles: f32,
    unipolar: bool,
    phase: Option<f32>,
    height: f32,
    width: Option<f32>,
}

impl<F: Fn(f32) -> f32> ShapeView<F> {
    /// A display for `shape`, a function from the phase (0 to 1) to a value from -1 to 1.
    pub fn new(shape: F) -> Self {
        Self { shape, cycles: 1.0, unipolar: false, phase: None, height: 64.0, width: None }
    }

    /// How many cycles to show. The default is one.
    pub fn cycles(mut self, cycles: f32) -> Self {
        self.cycles = cycles.max(0.1);
        self
    }

    /// The shape goes from 0 to 1 instead of from -1 to 1.
    pub fn unipolar(mut self) -> Self {
        self.unipolar = true;
        self
    }

    /// Mark where in the cycle the shape is right now (0 to 1), in every cycle shown.
    pub fn phase(mut self, phase: Option<f32>) -> Self {
        self.phase = phase;
        self
    }

    /// Height in points.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Width in points. Without it the display fills the available width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Draw the shape.
    pub fn show(self, ui: &mut Ui) {
        let lowest = if self.unipolar { 0.0 } else { -1.0 };
        let mut screen =
            Screen::new().x_range(0.0, self.cycles).y_range(lowest, 1.0).height(self.height);
        if let Some(width) = self.width {
            screen = screen.width(width);
        }
        screen.show(ui, |canvas| {
            let whole_cycles: Vec<f32> =
                (0..=self.cycles.floor() as usize).map(|n| n as f32).collect();
            canvas.grid_x(&whole_cycles);
            canvas.grid_y(&[0.0]);
            // The very last point belongs to the end of a cycle, not to the start of the next.
            let ends_on_a_cycle = self.cycles.fract() == 0.0;
            let phase_at =
                |x: f32| if ends_on_a_cycle && x >= self.cycles { 1.0 } else { x.fract() };
            canvas.plot(|x| (self.shape)(phase_at(x)), Pen::trace().fill_to(0.0));

            if let Some(phase) = self.phase {
                let phase = phase.rem_euclid(1.0);
                for cycle in &whole_cycles {
                    let x = cycle + phase;
                    if x <= self.cycles {
                        canvas.vline(x, Pen::ghost());
                        canvas.dot(x, (self.shape)(phase), Pen::trace().width(2.5));
                    }
                }
                canvas.animate();
            }
        });
    }
}

/// A recording: the waveform, with an optional playhead and a marked region.
///
/// Positions are fractions of the recording: `0.0` is its start, `1.0` its end.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::{WaveformView, sample_ranges};
///
/// let samples: Vec<f32> = (0..48_000).map(|n| (n as f32 * 0.01).sin()).collect();
/// // Once, when the recording is loaded: reduce it to what a display needs.
/// let overview = sample_ranges(&samples, 400);
///
/// // Every frame:
/// let pressed = WaveformView::new(&overview).playhead(Some(0.25)).region(Some((0.1, 0.6))).show(ui);
/// if let Some(position) = pressed.x.new_value {
///     // The user clicked or dragged on the waveform: seek to `position`.
/// }
/// # });
/// ```
#[derive(Debug, Clone, Copy)]
#[must_use = "call `.show(ui)` to draw the waveform"]
pub struct WaveformView<'a> {
    overview: &'a [(f32, f32)],
    playhead: Option<f32>,
    region: Option<(f32, f32)>,
    empty_text: &'a str,
    height: f32,
    width: Option<f32>,
}

impl<'a> WaveformView<'a> {
    /// A display for a recording that was reduced to `(lowest, highest)` pairs with
    /// [`sample_ranges`](crate::sample_ranges).
    pub fn new(overview: &'a [(f32, f32)]) -> Self {
        Self {
            overview,
            playhead: None,
            region: None,
            empty_text: "No audio loaded",
            height: 80.0,
            width: None,
        }
    }

    /// Where playback is right now.
    pub fn playhead(mut self, position: Option<f32>) -> Self {
        self.playhead = position;
        self
    }

    /// Highlight a part of the recording: a loop, a selection.
    pub fn region(mut self, region: Option<(f32, f32)>) -> Self {
        self.region = region;
        self
    }

    /// What to say when there is nothing to show. Tell the user how to change that.
    pub fn empty_text(mut self, empty_text: &'a str) -> Self {
        self.empty_text = empty_text;
        self
    }

    /// Height in points.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Width in points. Without it the display fills the available width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Draw the waveform. The response says where the user pressed or dragged on it (`x`, as a
    /// fraction of the recording), which you can use for seeking.
    pub fn show(self, ui: &mut Ui) -> PositionResponse {
        let mut screen = Screen::new().x_range(0.0, 1.0).y_range(-1.0, 1.0).height(self.height);
        if let Some(width) = self.width {
            screen = screen.width(width);
        }
        screen.show(ui, |canvas| {
            let pressed = canvas.touch("seek");
            canvas.grid_y(&[0.0]);
            if self.overview.is_empty() {
                canvas.text(0.5, 0.0, Align2::CENTER_CENTER, self.empty_text);
                return pressed;
            }
            if let Some((from, to)) = self.region {
                canvas.span_x(from, to, canvas.theme().trace);
            }
            canvas.waveform_ranges(self.overview, Pen::trace());
            if let Some(position) = self.playhead {
                canvas.vline(position, Pen::trace().color(canvas.theme().screen_text).width(1.5));
                canvas.animate();
            }
            pressed
        })
    }
}

/// A spectrum analyzer display: level against frequency, from 20 Hz to 20 kHz.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::SpectrumView;
///
/// // In a plugin these come from a `dsp_kit::spectrum::SpectrumAnalyzer`.
/// let levels_db = vec![-60.0; 1025];
/// SpectrumView::new(&levels_db, 48_000.0).show(ui);
/// # });
/// ```
///
/// To draw more on the same screen (the curve of an equalizer on top of the spectrum, say),
/// build your own from a [`Screen`]: [`Canvas::frequency_grid`](crate::Canvas::frequency_grid)
/// and [`Canvas::spectrum`](crate::Canvas::spectrum) are the two lines this display is
/// made of.
#[derive(Debug, Clone, Copy)]
#[must_use = "call `.show(ui)` to draw the spectrum"]
pub struct SpectrumView<'a> {
    levels_db: &'a [f32],
    sample_rate: f32,
    range_db: (f32, f32),
    height: f32,
    width: Option<f32>,
}

impl<'a> SpectrumView<'a> {
    /// `levels_db` holds the level of evenly spaced frequencies from 0 Hz to half of
    /// `sample_rate`.
    pub fn new(levels_db: &'a [f32], sample_rate: f32) -> Self {
        Self { levels_db, sample_rate, range_db: (-90.0, 0.0), height: 150.0, width: None }
    }

    /// The levels at the bottom and the top of the display, in dB. From -90 to 0 unless set.
    pub fn range_db(mut self, lowest: f32, highest: f32) -> Self {
        self.range_db = (lowest, highest);
        self
    }

    /// Height in points.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Width in points. Without it the display fills the available width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Draw the spectrum.
    pub fn show(self, ui: &mut Ui) {
        let (lowest, highest) = self.range_db;
        let mut screen =
            Screen::new().x_log(20.0, 20_000.0).y_range(lowest, highest).height(self.height);
        if let Some(width) = self.width {
            screen = screen.width(width);
        }
        screen.show(ui, |canvas| {
            canvas.frequency_grid();
            // A line every 20 dB (every 10 dB on a small range), labelled along the left.
            let step = if highest - lowest > 60.0 { 20.0 } else { 10.0 };
            let mut level = (highest / step).floor() * step;
            if level >= highest {
                level -= step;
            }
            while level > lowest {
                canvas.grid_y(&[level]);
                canvas.label_y(level, &format!("{level:.0}"));
                level -= step;
            }
            canvas.spectrum(self.levels_db, self.sample_rate, Pen::trace().fill_to(lowest));
            canvas.animate();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;
    use egui::{Rect, vec2};

    #[test]
    fn stages_start_and_end_exactly_where_asked() {
        let points: Vec<_> = stage(1.0, 2.0, 0.25, 0.75).collect();
        assert_eq!(points[0], (1.0, 0.25));
        let last = points[points.len() - 1];
        assert!((last.0 - 2.0).abs() < 1e-6 && (last.1 - 0.75).abs() < 1e-6);
        // Fast at first: halfway through the time, more than half of the way there.
        assert!(points[points.len() / 2].1 > 0.5);
    }

    #[test]
    fn dragging_the_decay_handle_changes_decay_and_sustain_only() {
        let mut stage = Stage::new();
        let (attack, mut decay, mut sustain, release) = (0.5, 0.5, 0.5, 0.5);
        let mut touched = (false, false);
        let mut area = Rect::NOTHING;
        let mut frame = |stage: &mut Stage, decay: &mut f32, sustain: &mut f32| {
            stage.frame(|ui| {
                // 376 wide with a margin of 8: 100 pixels for every unit of the x axis.
                let envelope = EnvelopeView::new(attack, *decay, *sustain, release)
                    .longest_time(2.0)
                    .width(376.0)
                    .height(116.0)
                    .show(ui);
                envelope.decay.apply_to(decay, 0.1);
                envelope.sustain.apply_to(sustain, 0.1);
                touched.0 |= envelope.attack.is_some();
                touched.1 |= envelope.release.is_some();
                area = ui.min_rect();
            });
            area
        };

        // Half a second is a quarter of the longest time, so half a unit wide: the attack
        // ends at x = 0.5 and the decay at x = 1.0, at the height of the sustain level.
        let area = frame(&mut stage, &mut decay, &mut sustain);
        let handle = area.left_top() + vec2(8.0 + 100.0, 8.0 + 50.0);
        stage.press(handle);
        frame(&mut stage, &mut decay, &mut sustain);
        stage.move_to(handle + vec2(50.0, 25.0));
        frame(&mut stage, &mut decay, &mut sustain);
        stage.release(handle + vec2(50.0, 25.0));
        frame(&mut stage, &mut decay, &mut sustain);

        // The decay is now one unit wide, which is the longest time, and the sustain a quarter.
        assert!((decay - 2.0).abs() < 1e-3, "decay is {decay}");
        assert!((sustain - 0.25).abs() < 1e-3, "sustain is {sustain}");
        assert_eq!(touched, (false, false), "attack and release were not touched");
    }
}
