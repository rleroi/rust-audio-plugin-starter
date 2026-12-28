//! Level meters.

use crate::cell::Cell;
use crate::screen::Screen;
use crate::theme::{Theme, text};
use egui::{Align2, Color32, FontId, Ui, pos2, vec2};
use std::borrow::Cow;

/// How many channels one meter can show.
pub const MAX_CHANNELS: usize = 8;
/// How fast the bars fall back after a peak, in decibels per second.
const FALL_SPEED: f32 = 26.0;
/// How long the highest level stays marked, in seconds.
const HOLD_TIME: f64 = 1.5;
const BAR_WIDTH: f32 = 8.0;
const BAR_GAP: f32 = 2.0;
const SCALE_WIDTH: f32 = 18.0;
const MARGIN: f32 = 6.0;
/// Above this level the meter turns to its warning colour.
const HOT_DB: f32 = -12.0;
/// Above this level the signal clips.
const CLIP_DB: f32 = 0.0;

/// A level meter: one bar per channel, on a decibel scale, with a mark that holds the highest
/// level for a moment.
///
/// Give it the newest peak level of every channel, as a linear amplitude (`1.0` is full scale).
/// The meter does the rest: it converts to decibels, lets the bars fall back smoothly, and
/// keeps redrawing itself.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::LevelMeter;
///
/// let (left, right) = (0.5, 0.25); // from your processor, see `dsp_kit::Meter`
/// LevelMeter::new(&[left, right]).label("Output").show(ui);
/// # });
/// ```
///
/// For the amount by which a compressor or limiter turns the signal down, use
/// [`LevelMeter::gain_reduction`]: its bar hangs from the top.
#[derive(Debug, Clone)]
#[must_use = "call `.show(ui)` to draw the meter"]
pub struct LevelMeter<'a> {
    levels: [f32; MAX_CHANNELS],
    channels: usize,
    reduction_db: Option<f32>,
    label: Cow<'a, str>,
    height: f32,
    lowest_db: f32,
    highest_db: f32,
}

/// What the meter remembers between frames.
#[derive(Debug, Clone, Copy)]
struct Ballistics {
    shown_db: [f32; MAX_CHANNELS],
    held_db: [f32; MAX_CHANNELS],
    held_until: [f64; MAX_CHANNELS],
    last_time: f64,
}

impl<'a> LevelMeter<'a> {
    /// A meter for the given peak levels (linear amplitudes), one per channel.
    pub fn new(levels: &[f32]) -> Self {
        let channels = levels.len().min(MAX_CHANNELS);
        let mut shown = [0.0; MAX_CHANNELS];
        shown[..channels].copy_from_slice(&levels[..channels]);
        Self {
            levels: shown,
            channels,
            reduction_db: None,
            label: Cow::Borrowed(""),
            height: 96.0,
            lowest_db: -60.0,
            highest_db: 6.0,
        }
    }

    /// A meter for gain reduction: `reduction_db` is how many decibels the signal is being
    /// turned down right now (`6.0` for a reduction of 6 dB).
    pub fn gain_reduction(reduction_db: f32) -> Self {
        Self {
            levels: [0.0; MAX_CHANNELS],
            channels: 0,
            reduction_db: Some(reduction_db.abs()),
            label: Cow::Borrowed(""),
            height: 96.0,
            lowest_db: -24.0,
            highest_db: 0.0,
        }
    }

    /// The name shown below the meter.
    pub fn label(mut self, label: impl Into<Cow<'a, str>>) -> Self {
        self.label = label.into();
        self
    }

    /// Height of the meter in points.
    pub fn height(mut self, height: f32) -> Self {
        self.height = height.max(40.0);
        self
    }

    /// The decibel range the meter shows. The default is -60 to +6 for levels and -24 to 0 for
    /// gain reduction.
    pub fn range_db(mut self, lowest_db: f32, highest_db: f32) -> Self {
        self.lowest_db = lowest_db.min(highest_db - 1.0);
        self.highest_db = highest_db;
        self
    }

    /// Draw the meter.
    pub fn show(self, ui: &mut Ui) {
        let theme = Theme::of(ui.ctx());
        let bars = if self.reduction_db.is_some() { 1 } else { self.channels.max(1) };
        let bars_width = bars as f32 * BAR_WIDTH + (bars - 1) as f32 * BAR_GAP;
        let width = MARGIN * 2.0 + SCALE_WIDTH + bars_width;
        let cell = Cell::allocate(ui, vec2(width, self.height), &self.label);
        let (lowest, highest) = (self.lowest_db, self.highest_db);

        // What to show: for levels, bars that fall back slowly; for gain reduction, the value
        // as it is (the compressor already moves smoothly).
        let now = ui.input(|input| input.time);
        let mut state =
            ui.data(|data| data.get_temp::<Ballistics>(cell.id)).unwrap_or(Ballistics {
                shown_db: [lowest; MAX_CHANNELS],
                held_db: [lowest; MAX_CHANNELS],
                held_until: [0.0; MAX_CHANNELS],
                last_time: now,
            });
        let elapsed = (now - state.last_time).clamp(0.0, 0.1) as f32;
        state.last_time = now;
        let mut moving = false;
        for (channel, level) in self.levels[..self.channels].iter().enumerate() {
            let level_db = to_db(*level).clamp(lowest, highest);
            let fallen = state.shown_db[channel] - FALL_SPEED * elapsed;
            state.shown_db[channel] = level_db.max(fallen).max(lowest);
            if level_db >= state.held_db[channel] {
                state.held_db[channel] = level_db;
                state.held_until[channel] = now + HOLD_TIME;
            } else if now > state.held_until[channel] {
                state.held_db[channel] =
                    (state.held_db[channel] - FALL_SPEED * elapsed).max(state.shown_db[channel]);
            }
            moving |= state.held_db[channel] > lowest;
        }
        ui.data_mut(|data| data.insert_temp(cell.id, state));

        // The meter is fed by the audio thread, which cannot ask for a redraw. So the meter
        // asks: at full speed while something moves, a few times per second otherwise.
        if moving || self.reduction_db.is_some_and(|reduction| reduction > 0.05) {
            ui.ctx().request_repaint();
        } else {
            ui.ctx().request_repaint_after_secs(0.1);
        }

        if !ui.is_rect_visible(cell.rect) {
            return;
        }
        cell.paint_label(ui, &theme, &self.label);
        let readout = match self.reduction_db {
            Some(reduction_db) => format!("-{reduction_db:.1} dB"),
            None => {
                let held = state.held_db[..self.channels].iter().copied().fold(lowest, f32::max);
                if held <= lowest { "-inf dB".to_owned() } else { format!("{held:+.1} dB") }
            }
        };
        cell.paint_value(ui, &theme, &readout);

        // Drawn at the cell's position, on a screen whose x axis counts pixels.
        let inner_width = width - 2.0 * MARGIN;
        let mut screen_ui = ui.new_child(egui::UiBuilder::new().max_rect(cell.control));
        Screen::new()
            .width(width)
            .height(self.height)
            .margin(MARGIN)
            .x_range(0.0, inner_width)
            .y_range(lowest, highest)
            .show(&mut screen_ui, |canvas| {
                // The scale: a line and a number every 12 dB.
                let font = FontId::proportional(text::SMALL - 1.5);
                let mut mark_db = if highest >= 0.0 { 0.0 } else { highest };
                while mark_db >= lowest {
                    let at = canvas.to_pixels(SCALE_WIDTH - 4.0, mark_db);
                    canvas.painter().text(
                        pos2(
                            at.x,
                            at.y.clamp(canvas.rect().top() + 4.0, canvas.rect().bottom() - 1.5),
                        ),
                        Align2::RIGHT_CENTER,
                        format!("{:.0}", mark_db.abs()),
                        font.clone(),
                        theme.screen_text,
                    );
                    mark_db -= 12.0;
                }

                for bar in 0..bars {
                    let left = SCALE_WIDTH + bar as f32 * (BAR_WIDTH + BAR_GAP);
                    let right = left + BAR_WIDTH;
                    // The unlit bar, then the lit part on top of it.
                    canvas.bar((left, lowest), (right, highest), theme.screen_grid);
                    match self.reduction_db {
                        Some(reduction_db) => {
                            let bottom = (-reduction_db).max(lowest);
                            canvas.bar((left, bottom), (right, highest), theme.trace);
                        }
                        None => {
                            let shown = state.shown_db[bar];
                            for (from, to, color) in zones(&theme, lowest, highest) {
                                if shown > from {
                                    canvas.bar((left, from), (right, shown.min(to)), color);
                                }
                            }
                            let held = state.held_db[bar];
                            if held > lowest {
                                let mark = canvas.to_pixels(left, held).y.round();
                                canvas.painter().rect_filled(
                                    egui::Rect::from_min_max(
                                        pos2(canvas.to_pixels(left, held).x, mark - 1.0),
                                        pos2(canvas.to_pixels(right, held).x, mark + 1.0),
                                    ),
                                    0.0,
                                    color_at(&theme, held),
                                );
                            }
                        }
                    }
                }
            });
    }
}

/// The decibel ranges of the three colours of a level meter.
fn zones(theme: &Theme, lowest: f32, highest: f32) -> [(f32, f32, Color32); 3] {
    [
        (lowest, HOT_DB.min(highest), theme.meter_safe),
        (HOT_DB, CLIP_DB.min(highest), theme.meter_hot),
        (CLIP_DB, highest, theme.meter_clip),
    ]
}

fn color_at(theme: &Theme, level_db: f32) -> Color32 {
    if level_db > CLIP_DB {
        theme.meter_clip
    } else if level_db > HOT_DB {
        theme.meter_hot
    } else {
        theme.meter_safe
    }
}

/// Linear amplitude to decibels, with silence at -100 dB.
fn to_db(amplitude: f32) -> f32 {
    if amplitude > 1e-5 { 20.0 * amplitude.log10() } else { -100.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;

    #[test]
    fn converts_amplitude_to_decibels() {
        assert!((to_db(1.0) - 0.0).abs() < 1e-5);
        assert!((to_db(0.5) + 6.0206).abs() < 1e-3);
        assert_eq!(to_db(0.0), -100.0);
        assert_eq!(to_db(-1.0), -100.0);
    }

    #[test]
    fn bars_jump_up_and_fall_back_slowly() {
        let mut stage = Stage::new();
        // Shows the meter for one frame and returns what it remembers afterwards.
        let frame = |stage: &mut Stage, level: f32| {
            let mut id = egui::Id::NULL;
            stage.frame(|ui| {
                // The meter keeps its state under the id of its cell: the next widget's id.
                id = ui.next_auto_id();
                LevelMeter::new(&[level]).show(ui);
            });
            stage.ctx().data(|data| data.get_temp::<Ballistics>(id))
        };

        let first = frame(&mut stage, 1.0).unwrap();
        assert_eq!(first.shown_db[0], 0.0);

        // Silence for half a second: the bar has fallen by about 13 dB, the mark still holds.
        let mut later = first;
        for _ in 0..30 {
            later = frame(&mut stage, 0.0).unwrap();
        }
        assert!((later.shown_db[0] + 13.0).abs() < 0.6, "shown: {}", later.shown_db[0]);
        assert_eq!(later.held_db[0], 0.0);

        // After the hold time the mark falls too, and never below the bar.
        let mut end = later;
        for _ in 0..240 {
            end = frame(&mut stage, 0.0).unwrap();
        }
        assert_eq!(end.shown_db[0], -60.0);
        assert_eq!(end.held_db[0], -60.0);
    }
}
