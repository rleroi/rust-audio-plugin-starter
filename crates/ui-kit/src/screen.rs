//! The screen: a dark display set into the faceplate, and the base for every visual element.
//!
//! Envelope shapes, LFO curves, waveforms, frequency responses, meters: they are all "a line on
//! a screen", and they should all look like they belong together. Instead of one widget per
//! idea, this module gives you a canvas that speaks your units and knows the house style:
//!
//! ```
//! # egui::__run_test_ui(|ui| {
//! use ui_kit::{Pen, Screen};
//!
//! // One cycle of a sine wave, with a soft fill underneath.
//! Screen::new().x_range(0.0, 1.0).y_range(-1.0, 1.0).height(80.0).show(ui, |canvas| {
//!     canvas.grid_y(&[0.0]);
//!     canvas.plot(|x| (x * std::f32::consts::TAU).sin(), Pen::trace().fill_to(0.0));
//! });
//! # });
//! ```
//!
//! You work in *values* (seconds, Hz, dB, whatever your axes are). The canvas converts to
//! pixels, draws glow and fills, and handles the mouse for draggable [handles](Canvas::handle).
//! The finished displays in this crate ([`EnvelopeView`](crate::EnvelopeView),
//! [`ShapeView`](crate::ShapeView), [`WaveformView`](crate::WaveformView),
//! [`LevelMeter`](crate::LevelMeter)) are short, readable examples of how to use it.

use crate::control::Edit;
use crate::theme::{Theme, mix, space, text};
use egui::epaint::Mesh;
use egui::{
    Align2, Color32, CursorIcon, FontId, Id, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    Ui, Vec2, pos2, vec2,
};
use std::collections::VecDeque;
use std::fmt::Debug;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

/// How values are spread along an axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    /// Equal steps take equal space. Time, level in dB, most things.
    Linear,
    /// Equal *ratios* take equal space, so every octave is equally wide. Frequencies.
    Logarithmic,
}

/// One axis of a [`Screen`]: which values it shows, and how they are spread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    pub min: f32,
    pub max: f32,
    pub scale: Scale,
}

impl Axis {
    pub const fn linear(min: f32, max: f32) -> Self {
        Self { min, max, scale: Scale::Linear }
    }

    /// Both ends must be above zero.
    pub const fn logarithmic(min: f32, max: f32) -> Self {
        Self { min, max, scale: Scale::Logarithmic }
    }

    /// Where a value sits on the axis: `0.0` at `min`, `1.0` at `max`. Not clamped.
    pub fn position_of(&self, value: f32) -> f32 {
        match self.scale {
            Scale::Linear => (value - self.min) / (self.max - self.min),
            Scale::Logarithmic => {
                let smallest = self.min.max(f32::MIN_POSITIVE);
                (value.max(smallest) / smallest).ln() / (self.max / smallest).ln()
            }
        }
    }

    /// The value at a position on the axis (`0.0` to `1.0`). The opposite of
    /// [`position_of`](Self::position_of).
    pub fn value_at(&self, position: f32) -> f32 {
        match self.scale {
            Scale::Linear => self.min + (self.max - self.min) * position,
            Scale::Logarithmic => {
                let smallest = self.min.max(f32::MIN_POSITIVE);
                smallest * (self.max / smallest).powf(position)
            }
        }
    }
}

/// How a line is drawn on a [`Canvas`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pen {
    color: Option<Color32>,
    ghost: bool,
    width: f32,
    glow: bool,
    fill_to: Option<f32>,
}

impl Pen {
    /// The main line: bright, in the theme's trace colour, with a glow.
    pub const fn trace() -> Self {
        Self { color: None, ghost: false, width: 1.75, glow: true, fill_to: None }
    }

    /// A quiet line for things in the background: a reference curve, the previous state, a
    /// second signal.
    pub const fn ghost() -> Self {
        Self { color: None, ghost: true, width: 1.0, glow: false, fill_to: None }
    }

    /// Use a specific colour instead of the theme's.
    #[must_use]
    pub const fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    /// Line width in points.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Fill the area between the line and the value `y` with a soft gradient.
    #[must_use]
    pub const fn fill_to(mut self, y: f32) -> Self {
        self.fill_to = Some(y);
        self
    }

    /// Draw the line without its glow.
    #[must_use]
    pub const fn no_glow(mut self) -> Self {
        self.glow = false;
        self
    }

    fn resolved_color(&self, theme: &Theme) -> Color32 {
        self.color.unwrap_or(if self.ghost {
            theme.screen_text.gamma_multiply(0.55)
        } else {
            theme.trace
        })
    }
}

/// In which directions a [handle](Canvas::handle) can be dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Movement {
    /// Anywhere on the screen.
    Free,
    /// Left and right only: the handle changes the x value.
    Horizontal,
    /// Up and down only: the handle changes the y value.
    Vertical,
}

/// What the user did to a position on a screen during this frame: by dragging a
/// [handle](Canvas::handle), or by [touching](Canvas::touch) the screen.
///
/// `x` and `y` are in the values of the screen's axes. Each is an [`Edit`], the same report
/// that knobs and sliders give, so both can be connected to a plugin parameter.
#[derive(Debug, Clone)]
pub struct PositionResponse {
    /// The egui response of the handle or the screen.
    pub response: Response,
    /// What the user did to the horizontal position.
    pub x: Edit,
    /// What the user did to the vertical position.
    pub y: Edit,
}

impl PositionResponse {
    /// Apply what the user did to a pair of plain variables. Returns `true` if they changed.
    pub fn apply_to(&self, x: &mut f32, y: &mut f32, default_position: (f32, f32)) -> bool {
        let changed_x = self.x.apply_to(x, default_position.0);
        let changed_y = self.y.apply_to(y, default_position.1);
        changed_x || changed_y
    }
}

/// A display area. See the [module documentation](self).
#[derive(Debug, Clone, Copy)]
#[must_use = "call `.show(ui, |canvas| ...)` to draw the screen"]
pub struct Screen {
    x: Axis,
    y: Axis,
    width: Option<f32>,
    height: f32,
    margin: f32,
}

impl Screen {
    /// A screen that is as wide as the space available, with both axes running from 0 to 1.
    pub const fn new() -> Self {
        Self {
            x: Axis::linear(0.0, 1.0),
            y: Axis::linear(0.0, 1.0),
            width: None,
            height: 96.0,
            margin: 8.0,
        }
    }

    /// The horizontal axis shows the values from `min` to `max`, evenly spread.
    pub const fn x_range(mut self, min: f32, max: f32) -> Self {
        self.x = Axis::linear(min, max);
        self
    }

    /// The horizontal axis shows the values from `min` to `max` logarithmically (frequencies).
    pub const fn x_log(mut self, min: f32, max: f32) -> Self {
        self.x = Axis::logarithmic(min, max);
        self
    }

    /// The vertical axis shows the values from `min` (bottom) to `max` (top).
    pub const fn y_range(mut self, min: f32, max: f32) -> Self {
        self.y = Axis::linear(min, max);
        self
    }

    /// Height in points.
    pub const fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Width in points. Without it the screen fills the available width.
    pub const fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Space between the edge of the screen and the drawing area, in points.
    pub const fn margin(mut self, margin: f32) -> Self {
        self.margin = margin;
        self
    }

    /// Draw the screen, then call `draw` with a [`Canvas`] to put something on it.
    pub fn show<R>(self, ui: &mut Ui, draw: impl FnOnce(&mut Canvas<'_>) -> R) -> R {
        let theme = Theme::of(ui.ctx());
        let size = vec2(self.width.unwrap_or_else(|| ui.available_width()), self.height);
        let (frame, response) = ui.allocate_exact_size(size, Sense::hover());

        if ui.is_rect_visible(frame) {
            let painter = ui.painter();
            painter.rect_filled(frame, space::RADIUS, theme.screen);
            // A hairline that catches the light makes the screen look set into the plate.
            painter.rect_stroke(
                frame,
                space::RADIUS,
                Stroke::new(1.0, mix(theme.screen, Color32::WHITE, 0.10)),
                egui::StrokeKind::Inside,
            );
        }

        let mut canvas = Canvas {
            painter: ui.painter_at(frame.shrink(1.0)),
            rect: frame.shrink(self.margin),
            id: response.id,
            x: self.x,
            y: self.y,
            theme,
            ui,
        };
        draw(&mut canvas)
    }
}

impl Default for Screen {
    fn default() -> Self {
        Self::new()
    }
}

/// What you draw on inside [`Screen::show`]. Positions are given in the values of the axes.
pub struct Canvas<'a> {
    ui: &'a mut Ui,
    painter: Painter,
    rect: Rect,
    id: Id,
    x: Axis,
    y: Axis,
    theme: Theme,
}

impl Canvas<'_> {
    // --- Geometry ----------------------------------------------------------------------------

    /// The drawing area in window coordinates.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn x_axis(&self) -> Axis {
        self.x
    }

    pub fn y_axis(&self) -> Axis {
        self.y
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The egui painter, clipped to the screen. For anything the methods here do not cover.
    pub fn painter(&self) -> &Painter {
        &self.painter
    }

    /// The egui `Ui`, for placing ordinary widgets on the screen.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    /// Convert values to a position in the window.
    pub fn to_pixels(&self, x: f32, y: f32) -> Pos2 {
        // Clamp far outside the screen so that wild values cannot produce enormous shapes.
        let across = self.x.position_of(x).clamp(-1.0, 2.0);
        let up = self.y.position_of(y).clamp(-1.0, 2.0);
        pos2(
            self.rect.left() + across * self.rect.width(),
            self.rect.bottom() - up * self.rect.height(),
        )
    }

    /// Convert a position in the window to values. The opposite of
    /// [`to_pixels`](Self::to_pixels).
    pub fn to_values(&self, position: Pos2) -> (f32, f32) {
        let across = (position.x - self.rect.left()) / self.rect.width().max(1.0);
        let up = (self.rect.bottom() - position.y) / self.rect.height().max(1.0);
        (self.x.value_at(across), self.y.value_at(up))
    }

    /// Draw with another vertical scale for a moment: everything `draw` does reads its y
    /// values on a scale from `min` to `max`. After that the screen's own scale is back.
    ///
    /// For two things that share a screen but not a unit, such as a spectrum (a level, from
    /// -96 to 0 dB) behind the curve of an equalizer (a gain, from -18 to +18 dB):
    ///
    /// ```
    /// # egui::__run_test_ui(|ui| {
    /// use ui_kit::{Pen, Screen};
    ///
    /// # let levels_db = [-60.0; 64];
    /// Screen::new().x_log(20.0, 20_000.0).y_range(-18.0, 18.0).show(ui, |canvas| {
    ///     canvas.with_y_range(-96.0, 0.0, |canvas| {
    ///         canvas.spectrum(&levels_db, 48_000.0, Pen::ghost());
    ///     });
    ///     canvas.plot(|_hz| 0.0, Pen::trace());
    /// });
    /// # });
    /// ```
    pub fn with_y_range<R>(&mut self, min: f32, max: f32, draw: impl FnOnce(&mut Self) -> R) -> R {
        let usual = std::mem::replace(&mut self.y, Axis::linear(min, max));
        let result = draw(self);
        self.y = usual;
        result
    }

    /// Where the mouse is, in values. `None` when it is not over the drawing area.
    pub fn pointer(&self) -> Option<(f32, f32)> {
        let position = self.ui.input(|input| input.pointer.hover_pos())?;
        self.rect.contains(position).then(|| self.to_values(position))
    }

    // --- Background --------------------------------------------------------------------------

    /// Vertical grid lines at these x values.
    pub fn grid_x(&self, values: &[f32]) {
        let stroke = Stroke::new(1.0, self.theme.screen_grid);
        for value in values {
            let x = self.to_pixels(*value, self.y.min).x;
            self.painter.vline(x, self.rect.y_range(), stroke);
        }
    }

    /// Horizontal grid lines at these y values.
    pub fn grid_y(&self, values: &[f32]) {
        let stroke = Stroke::new(1.0, self.theme.screen_grid);
        for value in values {
            let y = self.to_pixels(self.x.min, *value).y;
            self.painter.hline(self.rect.x_range(), y, stroke);
        }
    }

    /// The usual background of a frequency display: lines at 100 Hz, 1 kHz and 10 kHz with
    /// their labels, and fainter lines at the 2s and 5s in between. For a screen whose x axis
    /// is in Hz ([`Screen::x_log`]).
    pub fn frequency_grid(&self) {
        let visible = |hz: f32| hz > self.x.min * 1.05 && hz < self.x.max * 0.95;
        let faint = Stroke::new(1.0, self.theme.screen_grid.gamma_multiply(0.5));
        for decade in [10.0, 100.0, 1_000.0, 10_000.0] {
            for multiple in [2.0, 5.0] {
                let hz = decade * multiple;
                if visible(hz) {
                    self.painter.vline(
                        self.to_pixels(hz, self.y.min).x,
                        self.rect.y_range(),
                        faint,
                    );
                }
            }
        }
        for (hz, label) in [(100.0, "100"), (1_000.0, "1k"), (10_000.0, "10k")] {
            if visible(hz) {
                self.grid_x(&[hz]);
                self.label_x(hz, label);
            }
        }
    }

    /// A small label at the bottom edge, at this x value.
    pub fn label_x(&self, value: f32, label: &str) {
        let position = pos2(self.to_pixels(value, self.y.min).x + 3.0, self.rect.bottom());
        self.text_at(position, Align2::LEFT_BOTTOM, label);
    }

    /// A small label at the left edge, at this y value.
    pub fn label_y(&self, value: f32, label: &str) {
        let position = pos2(self.rect.left(), self.to_pixels(self.x.min, value).y - 1.0);
        self.text_at(position, Align2::LEFT_BOTTOM, label);
    }

    /// A small label anywhere, anchored at its `align` corner.
    pub fn text(&self, x: f32, y: f32, align: Align2, label: &str) {
        self.text_at(self.to_pixels(x, y), align, label);
    }

    fn text_at(&self, position: Pos2, align: Align2, label: &str) {
        let font = FontId::proportional(text::SMALL);
        self.painter.text(position, align, label, font, self.theme.screen_text);
    }

    /// Tint the region between two x values, for example a loop or a selection.
    pub fn span_x(&self, from: f32, to: f32, color: Color32) {
        let left = self.to_pixels(from, self.y.min).x;
        let right = self.to_pixels(to, self.y.min).x;
        let region = Rect::from_x_y_ranges(left.min(right)..=left.max(right), self.rect.y_range());
        self.painter.rect_filled(region, 0.0, color.gamma_multiply(0.18));
    }

    /// A filled rectangle between two corners given in values: a meter bar, a step in a
    /// sequencer, a bar of a spectrum.
    pub fn bar(&self, from: (f32, f32), to: (f32, f32), color: Color32) {
        let region = Rect::from_two_pos(self.to_pixels(from.0, from.1), self.to_pixels(to.0, to.1));
        self.painter.rect_filled(region, 0.0, color);
    }

    // --- Lines -------------------------------------------------------------------------------

    /// A line through the given `(x, y)` points.
    pub fn line(&self, points: impl IntoIterator<Item = (f32, f32)>, pen: Pen) {
        let pixels: Vec<Pos2> = points
            .into_iter()
            .filter(|(x, y)| x.is_finite() && y.is_finite())
            .map(|(x, y)| self.to_pixels(x, y))
            .collect();
        self.stroke_pixels(pixels, pen);
    }

    /// The graph of a function: `function` is asked for the y value at every pixel column.
    ///
    /// ```
    /// # egui::__run_test_ui(|ui| {
    /// # use ui_kit::{Pen, Screen};
    /// // A low-pass filter's frequency response from 20 Hz to 20 kHz, in dB.
    /// let cutoff = 1_000.0_f32;
    /// Screen::new().x_log(20.0, 20_000.0).y_range(-36.0, 6.0).show(ui, |canvas| {
    ///     canvas.plot(|hz| -10.0 * (1.0 + (hz / cutoff).powi(2)).log10(), Pen::trace());
    /// });
    /// # });
    /// ```
    pub fn plot(&self, function: impl Fn(f32) -> f32, pen: Pen) {
        let columns = self.rect.width().round().max(1.0) as usize;
        let points = (0..=columns).map(|column| {
            let x = self.x.value_at(column as f32 / columns as f32);
            (x, function(x))
        });
        self.line(points, pen);
    }

    /// A spectrum: the level in dB of evenly spaced frequencies from 0 Hz to half the sample
    /// rate, as `dsp_kit::spectrum::SpectrumAnalyzer` produces them. For a screen with Hz on
    /// the x axis and dB on the y axis.
    ///
    /// On a logarithmic axis the bass has few values per pixel and the treble many per
    /// pixel. This draws a smooth line through the first and keeps the peaks of the second.
    pub fn spectrum(&self, levels_db: &[f32], sample_rate: f32, pen: Pen) {
        let columns = self.rect.width().round().max(1.0) as usize;
        let points = spectrum_points(levels_db, sample_rate, self.x, columns);
        self.line(points.into_iter().map(|(hz, level)| (hz, level.max(self.y.min))), pen);
    }

    /// A vertical line at this x value: a playhead, a marker.
    pub fn vline(&self, x: f32, pen: Pen) {
        self.line([(x, self.y.min), (x, self.y.max)], pen);
    }

    /// A horizontal line at this y value: a threshold, a zero line.
    pub fn hline(&self, y: f32, pen: Pen) {
        self.line([(self.x.min, y), (self.x.max, y)], pen);
    }

    /// A dot.
    pub fn dot(&self, x: f32, y: f32, pen: Pen) {
        let color = pen.resolved_color(&self.theme);
        let center = self.to_pixels(x, y);
        if pen.glow {
            self.painter.circle_filled(center, pen.width + 4.0, color.gamma_multiply(0.18));
        }
        self.painter.circle_filled(center, pen.width + 1.0, color);
    }

    /// Audio samples as a waveform across the full width of the screen, whatever the x axis is.
    /// The y axis should cover `-1.0..=1.0`.
    ///
    /// Shows the highest and lowest sample of every pixel column, so no peak is lost when
    /// thousands of samples share one pixel. For long recordings, compute those ranges once
    /// with [`sample_ranges`] and use [`waveform_ranges`](Self::waveform_ranges) instead.
    pub fn waveform(&self, samples: &[f32], pen: Pen) {
        let columns = self.rect.width().round().max(1.0) as usize;
        self.waveform_ranges(&sample_ranges(samples, columns), pen);
    }

    /// A waveform from precomputed `(lowest, highest)` sample ranges, stretched across the full
    /// width of the screen. See [`sample_ranges`].
    pub fn waveform_ranges(&self, ranges: &[(f32, f32)], pen: Pen) {
        if ranges.is_empty() {
            return;
        }
        let color = pen.resolved_color(&self.theme);
        let y_of = |value: f32| self.to_pixels(self.x.min, value).y;
        let step = self.rect.width() / ranges.len() as f32;
        let (mut top, mut bottom) = (Vec::new(), Vec::new());
        for (index, (low, high)) in ranges.iter().enumerate() {
            let x = self.rect.left() + (index as f32 + 0.5) * step;
            top.push(pos2(x, y_of(*high)));
            // Never thinner than a hairline, so silence still shows as a line.
            bottom.push(pos2(x, y_of(*low).max(y_of(*high) + 1.0)));
        }

        // The body of the waveform, then a crisp outline on both sides.
        let mut mesh = Mesh::default();
        let body = color.gamma_multiply(0.45);
        for (upper, lower) in top.iter().zip(&bottom) {
            mesh.colored_vertex(*upper, body);
            mesh.colored_vertex(*lower, body);
        }
        for column in 0..top.len().saturating_sub(1) as u32 {
            let first = column * 2;
            mesh.add_triangle(first, first + 1, first + 2);
            mesh.add_triangle(first + 1, first + 2, first + 3);
        }
        self.painter.add(Shape::mesh(mesh));
        let outline = Stroke::new(1.0, color);
        self.painter.line(top, outline);
        self.painter.line(bottom, outline);
    }

    fn stroke_pixels(&self, pixels: Vec<Pos2>, pen: Pen) {
        if pixels.len() < 2 {
            return;
        }
        let color = pen.resolved_color(&self.theme);

        if let Some(fill_to) = pen.fill_to {
            // A gradient from the line down (or up) to the baseline: bright at the line, fading
            // to nothing. Two vertices per point, joined into a strip of triangles.
            let baseline = self.to_pixels(self.x.min, fill_to).y;
            let (near, far) = (color.gamma_multiply(0.30), Color32::TRANSPARENT);
            let mut mesh = Mesh::default();
            for pixel in &pixels {
                mesh.colored_vertex(*pixel, near);
                mesh.colored_vertex(pos2(pixel.x, baseline), far);
            }
            for segment in 0..(pixels.len() - 1) as u32 {
                let first = segment * 2;
                mesh.add_triangle(first, first + 1, first + 2);
                mesh.add_triangle(first + 1, first + 2, first + 3);
            }
            self.painter.add(Shape::mesh(mesh));
        }

        if pen.glow {
            // Two wide, faint copies under the line read as a soft glow.
            self.painter
                .line(pixels.clone(), Stroke::new(pen.width + 6.0, color.gamma_multiply(0.07)));
            self.painter
                .line(pixels.clone(), Stroke::new(pen.width + 2.5, color.gamma_multiply(0.18)));
        }
        self.painter.line(pixels, Stroke::new(pen.width, color));
    }

    // --- Interaction -------------------------------------------------------------------------

    /// A point the user can drag, at `(x, y)`.
    ///
    /// Like every control in this crate, a handle does not move by itself: it reports where
    /// the user wants it, and you decide what that means for your values. Draw handles last,
    /// so they sit on top of your lines.
    ///
    /// `name` must be different for every handle on a screen: a text, or for handles made in a
    /// loop something like `("band", index)`.
    pub fn handle(
        &mut self,
        name: impl Hash + Debug,
        x: f32,
        y: f32,
        movement: Movement,
    ) -> PositionResponse {
        let id = self.id.with(name);
        let center = self.to_pixels(x, y);
        let hit_area = Rect::from_center_size(center, Vec2::splat(22.0));
        let response = self.ui.interact(hit_area, id, Sense::click_and_drag());
        let (started, held, ended) =
            (response.drag_started(), response.dragged(), response.drag_stopped());
        if held {
            self.ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if response.hovered() {
            self.ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }

        // Remember where inside the handle it was grabbed, so it does not jump to the mouse.
        let grab_id = id.with("grab");
        if started {
            let pressed_at = self.ui.input(|input| input.pointer.press_origin()).unwrap_or(center);
            self.ui.data_mut(|data| data.insert_temp(grab_id, pressed_at - center));
        }
        let mut wanted = None;
        if let (true, Some(pointer)) = (held, response.interact_pointer_pos()) {
            let offset = self.ui.data(|data| data.get_temp::<Vec2>(grab_id)).unwrap_or(Vec2::ZERO);
            wanted = Some(self.to_values(self.rect.clamp(pointer - offset)));
        }
        if ended {
            self.ui.data_mut(|data| data.remove::<Vec2>(grab_id));
        }

        let reset = response.double_clicked();
        let edit = |moves: bool, wanted: Option<f32>, current: f32| {
            if moves {
                let new_value = wanted.filter(|wanted| *wanted != current);
                Edit { started, new_value, ended, reset }
            } else {
                Edit::default()
            }
        };
        let result = PositionResponse {
            x: edit(movement != Movement::Vertical, wanted.map(|(x, _)| x), x),
            y: edit(movement != Movement::Horizontal, wanted.map(|(_, y)| y), y),
            response,
        };

        let color = self.theme.trace;
        if held || result.response.hovered() {
            self.painter.circle_filled(center, 11.0, color.gamma_multiply(0.16));
        }
        self.painter.circle_filled(center, 5.0, if held { color } else { self.theme.screen });
        self.painter.circle_stroke(center, 5.0, Stroke::new(1.75, color));
        result
    }

    /// Let the user press and drag anywhere on the screen, and report where. For pads, and for
    /// displays that are drawn on with the mouse: the steps of a sequencer, a curve.
    ///
    /// Unlike a [`handle`](Self::handle), this responds the moment the mouse button goes down,
    /// and the position jumps to the mouse. Call it *before* adding handles, so that handles
    /// stay on top.
    pub fn touch(&mut self, name: impl Hash + Debug) -> PositionResponse {
        let id = self.id.with(name);
        let response = self.ui.interact(self.rect.expand(4.0), id, Sense::click_and_drag());

        let down = response.is_pointer_button_down_on();
        let down_id = id.with("down");
        let was_down = self.ui.data(|data| data.get_temp::<bool>(down_id)).unwrap_or(false);
        self.ui.data_mut(|data| data.insert_temp(down_id, down));

        // A press and release within a single frame (a quick tap) never shows up as "down".
        let tapped = response.clicked() && !down && !was_down;
        let position = match (down || tapped, response.interact_pointer_pos()) {
            (true, Some(pointer)) => Some(self.to_values(self.rect.clamp(pointer))),
            _ => None,
        };
        let started = (down && !was_down) || tapped;
        let ended = (!down && was_down) || tapped;
        let reset = response.double_clicked();
        PositionResponse {
            x: Edit { started, new_value: position.map(|(x, _)| x), ended, reset },
            y: Edit { started, new_value: position.map(|(_, y)| y), ended, reset },
            response,
        }
    }

    /// A calmer version of a level for display: it follows `value` upwards at once, and
    /// comes back down at `fall_per_second`.
    ///
    /// Levels from the audio thread (`dsp_kit::Meter::take`) jump up and down with every
    /// frame. Shown as they are they flicker; shown through this they move like a meter.
    /// `name` must be different for every value on a screen.
    pub fn falling(&self, name: impl Hash + Debug, value: f32, fall_per_second: f32) -> f32 {
        let id = self.id.with(name);
        let elapsed = self.ui.input(|input| input.stable_dt).min(0.1);
        let previous = self.ui.data(|data| data.get_temp::<f32>(id)).unwrap_or(value);
        let shown = value.max(previous - fall_per_second * elapsed);
        self.ui.data_mut(|data| data.insert_temp(id, shown));
        if shown > value {
            self.ui.ctx().request_repaint(); // still falling: keep drawing
        }
        shown
    }

    /// The recent past of a value, as a line that scrolls by from right to left: a level,
    /// the gain reduction of a compressor, the output of an LFO.
    ///
    /// Call it once per frame with the value of that moment. It remembers the values for as
    /// long as they are on the screen, and draws them. For this, the x axis of the screen
    /// is in seconds and ends at zero, which is now: `x_range(-4.0, 0.0)` shows the last four
    /// seconds. `name` must be different for every history on a screen.
    ///
    /// ```
    /// # egui::__run_test_ui(|ui| {
    /// use ui_kit::{Pen, Screen};
    ///
    /// # let reduction_db = 3.0;
    /// // By how much a compressor has turned the sound down in the last four seconds.
    /// Screen::new().x_range(-4.0, 0.0).y_range(-24.0, 0.0).show(ui, |canvas| {
    ///     canvas.history("reduction", -reduction_db, Pen::trace().fill_to(0.0));
    /// });
    /// # });
    /// ```
    pub fn history(&self, name: impl Hash + Debug, value: f32, pen: Pen) {
        let id = self.id.with(name);
        let now = self.time();
        let shown_seconds = f64::from(-self.x.min.min(self.x.max));
        // The values live in egui's memory, like the state of every widget.
        let past =
            self.ui.data_mut(|data| data.get_temp_mut_or_default::<Arc<Mutex<Past>>>(id).clone());
        let points: Vec<(f32, f32)> = match past.lock() {
            Ok(mut past) => {
                past.add(now, value, shown_seconds);
                past.points(now).collect()
            }
            Err(_) => Vec::new(),
        };
        self.line(points, pen);
        self.animate();
    }

    /// Redraw the screen continuously. Call this while what you draw changes by itself: a
    /// playhead, a level, a spectrum. (egui otherwise only redraws when the user does
    /// something.)
    pub fn animate(&self) {
        self.ui.ctx().request_repaint();
    }

    /// The time in seconds since the plugin window opened, for animations.
    pub fn time(&self) -> f64 {
        self.ui.input(|input| input.time)
    }
}

/// The values of a [`Canvas::history`], oldest first, each with the time it was added.
#[derive(Debug, Clone, Default)]
struct Past(VecDeque<(f64, f32)>);

impl Past {
    /// Add the value of this moment, and forget what has scrolled off the screen.
    fn add(&mut self, now: f64, value: f32, shown_seconds: f64) {
        // The clock starts over when the window is opened again.
        if self.0.back().is_some_and(|(time, _)| *time > now) {
            self.0.clear();
        }
        match self.0.back_mut() {
            // egui sometimes draws a frame twice: then this moment is already there.
            Some((time, latest)) if *time == now => *latest = value,
            _ => self.0.push_back((now, value)),
        }
        // One value from before the left edge stays, so that the line runs up to the edge.
        while self.0.len() > 2 && self.0[1].0 < now - shown_seconds {
            self.0.pop_front();
        }
    }

    /// The line to draw: `(seconds from now, value)`, so the past has negative times.
    fn points(&self, now: f64) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.0.iter().map(move |(time, value)| ((time - now) as f32, *value))
    }
}

/// The points of a spectrum line, as `(Hz, dB)`: one for each of the `columns` pixel columns
/// of an axis in Hz.
fn spectrum_points(
    levels_db: &[f32],
    sample_rate: f32,
    axis: Axis,
    columns: usize,
) -> Vec<(f32, f32)> {
    if levels_db.len() < 2 || sample_rate <= 0.0 || columns == 0 {
        return Vec::new();
    }
    let last_bin = levels_db.len() - 1;
    let bins_per_hz = last_bin as f32 * 2.0 / sample_rate;
    // The position, counted in values, of the left edge of a pixel column.
    let edge = |column: usize| axis.value_at(column as f32 / columns as f32).max(0.0) * bins_per_hz;

    (0..columns)
        .filter_map(|column| {
            let (from, to) = (edge(column), edge(column + 1));
            let middle = (from + to) / 2.0;
            if middle > last_bin as f32 {
                return None; // beyond half the sample rate there is nothing to show
            }
            let (first, last) = (from.ceil() as usize, (to.ceil() as usize).min(last_bin + 1));
            let level = if first < last {
                // Several values share this column: show the loudest.
                levels_db[first..last].iter().copied().fold(f32::NEG_INFINITY, f32::max)
            } else {
                // The column lies between two values: a straight line from one to the other.
                let below = (middle.floor() as usize).min(last_bin - 1);
                let fraction = middle - below as f32;
                levels_db[below] + (levels_db[below + 1] - levels_db[below]) * fraction
            };
            Some((middle / bins_per_hz, level))
        })
        .collect()
}

/// Reduce audio samples to `count` ranges of `(lowest, highest)` sample value: everything a
/// waveform display needs, at a fraction of the size.
///
/// Do this once when a recording is loaded (not on the audio thread), keep the result, and draw
/// it every frame with [`Canvas::waveform_ranges`].
pub fn sample_ranges(samples: &[f32], count: usize) -> Vec<(f32, f32)> {
    if samples.is_empty() || count == 0 {
        return Vec::new();
    }
    (0..count)
        .map(|index| {
            let from = index * samples.len() / count;
            let to = ((index + 1) * samples.len() / count).clamp(from + 1, samples.len());
            samples[from.min(samples.len() - 1)..to]
                .iter()
                .fold((f32::MAX, f32::MIN), |(low, high), sample| {
                    (low.min(*sample), high.max(*sample))
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn another_vertical_scale_lasts_only_for_its_closure() {
        Stage::new().frame(|ui| {
            Screen::new().y_range(-24.0, 24.0).show(ui, |canvas| {
                let middle = canvas.to_pixels(0.0, 0.0).y;
                let inside = canvas.with_y_range(-96.0, 0.0, |canvas| {
                    assert_eq!(canvas.y_axis(), Axis::linear(-96.0, 0.0));
                    canvas.to_pixels(0.0, -48.0).y
                });
                assert!(close(inside, middle), "the middle of both scales is the same place");
                assert_eq!(canvas.y_axis(), Axis::linear(-24.0, 24.0));
            });
        });
    }

    #[test]
    fn a_history_keeps_what_is_on_the_screen() {
        let mut past = Past::default();
        // Ten seconds at 60 frames per second, on a screen that shows four.
        for frame in 0..600 {
            past.add(f64::from(frame) / 60.0, frame as f32, 4.0);
        }
        let points: Vec<(f32, f32)> = past.points(599.0 / 60.0).collect();

        assert_eq!(points.last(), Some(&(0.0, 599.0)), "the newest value is at the right edge");
        assert!(points[0].0 < -4.0, "the line starts just before the left edge");
        assert!(points[1].0 >= -4.0);
        assert!(points.len() < 245, "what has scrolled off is forgotten: {}", points.len());
    }

    #[test]
    fn a_history_counts_a_frame_once_and_starts_over_with_the_clock() {
        let mut past = Past::default();
        past.add(1.0, 0.1, 4.0);
        past.add(2.0, 0.2, 4.0);
        past.add(2.0, 0.3, 4.0); // the same frame, drawn again
        assert_eq!(past.points(2.0).collect::<Vec<_>>(), [(-1.0, 0.1), (0.0, 0.3)]);

        past.add(0.5, 0.9, 4.0); // the window was closed and opened again
        assert_eq!(past.points(0.5).collect::<Vec<_>>(), [(0.0, 0.9)]);
    }

    #[test]
    fn linear_axis_round_trips() {
        let axis = Axis::linear(-60.0, 12.0);
        assert!(close(axis.position_of(-60.0), 0.0));
        assert!(close(axis.position_of(12.0), 1.0));
        assert!(close(axis.position_of(-24.0), 0.5));
        assert!(close(axis.value_at(0.5), -24.0));
    }

    #[test]
    fn logarithmic_axis_gives_every_octave_the_same_width() {
        let axis = Axis::logarithmic(20.0, 20_480.0); // exactly ten octaves
        assert!(close(axis.position_of(20.0), 0.0));
        assert!(close(axis.position_of(40.0), 0.1));
        assert!(close(axis.position_of(640.0), 0.5));
        assert!(close(axis.position_of(20_480.0), 1.0));
        assert!(close(axis.value_at(0.5), 640.0));
        // Zero and negative values cannot be shown: they land at the left edge.
        assert!(close(axis.position_of(0.0), 0.0));
        assert!(close(axis.position_of(-5.0), 0.0));
    }

    #[test]
    fn a_spectrum_keeps_peaks_in_the_treble_and_is_smooth_in_the_bass() {
        // 1025 values from 0 Hz to 24 kHz: one every 23.4 Hz.
        let mut levels = vec![-90.0; 1025];
        levels[2] = -30.0; // 46.9 Hz
        levels[3] = -10.0; // 70.3 Hz
        levels[600] = -6.0; // 14.06 kHz, where one pixel covers several values
        let axis = Axis::logarithmic(20.0, 20_000.0);
        let points = spectrum_points(&levels, 48_000.0, axis, 300);

        assert_eq!(points.len(), 300);
        assert!(points.windows(2).all(|pair| pair[0].0 < pair[1].0), "from left to right");
        let loudest_near = |hz: f32, within: f32| {
            points
                .iter()
                .filter(|(at, _)| (at - hz).abs() < within)
                .map(|(_, level)| *level)
                .fold(f32::NEG_INFINITY, f32::max)
        };
        assert_eq!(loudest_near(14_062.5, 200.0), -6.0, "the single loud value is not skipped");

        // Between 46.9 and 70.3 Hz there are several pixels: they climb from -30 to -10.
        let climb: Vec<f32> = points
            .iter()
            .filter(|(hz, _)| (47.0..70.0).contains(hz))
            .map(|(_, level)| *level)
            .collect();
        assert!(climb.len() > 5, "{} points", climb.len());
        assert!(climb.windows(2).all(|pair| pair[1] > pair[0]), "{climb:?}");
        assert!(climb.iter().all(|level| (-30.0..-10.0).contains(level)));
    }

    #[test]
    fn a_spectrum_ends_at_half_the_sample_rate() {
        // At 22.05 kHz the values only go up to 11.025 kHz: the right of the screen stays empty.
        let levels = vec![-20.0; 513];
        let points = spectrum_points(&levels, 22_050.0, Axis::logarithmic(20.0, 20_000.0), 200);
        assert!(points.len() < 200 && points.len() > 150, "{} points", points.len());
        assert!(points.iter().all(|(hz, level)| *hz <= 11_025.0 && *level == -20.0));

        assert!(spectrum_points(&[], 48_000.0, Axis::logarithmic(20.0, 20_000.0), 200).is_empty());
        assert!(spectrum_points(&levels, 0.0, Axis::logarithmic(20.0, 20_000.0), 200).is_empty());
    }

    #[test]
    fn a_falling_value_rises_at_once_and_comes_down_slowly() {
        /// One frame with a screen that shows `value`. Returns what `falling` makes of it.
        fn frame(stage: &mut Stage, value: f32) -> f32 {
            let mut shown = 0.0;
            stage.frame(|ui| {
                Screen::new().show(ui, |canvas| shown = canvas.falling("level", value, 1.0));
            });
            shown
        }
        let mut stage = Stage::new();
        assert_eq!(frame(&mut stage, 0.2), 0.2);
        assert_eq!(frame(&mut stage, 0.9), 0.9, "up at once");

        // Half a second of silence at 60 frames per second, falling by 1.0 per second.
        let mut shown = 0.0;
        for _ in 0..30 {
            shown = frame(&mut stage, 0.0);
        }
        assert!((shown - 0.4).abs() < 0.02, "{shown}");
        for _ in 0..60 {
            shown = frame(&mut stage, 0.0);
        }
        assert_eq!(shown, 0.0, "and it stops at the value");
    }

    #[test]
    fn sample_ranges_keep_every_peak() {
        let samples = [0.0, 0.5, -1.0, 0.25, 0.75, -0.25, 0.1, 0.2];
        assert_eq!(sample_ranges(&samples, 2), [(-1.0, 0.5), (-0.25, 0.75)]);
        // More ranges than samples: every sample appears, some more than once.
        assert_eq!(sample_ranges(&[0.3, -0.3], 4).len(), 4);
        assert!(sample_ranges(&[], 4).is_empty());
        assert!(sample_ranges(&samples, 0).is_empty());
    }

    #[test]
    fn canvas_converts_between_values_and_pixels() {
        egui::__run_test_ui(|ui| {
            Screen::new()
                .x_range(0.0, 10.0)
                .y_range(-1.0, 1.0)
                .width(220.0)
                .height(120.0)
                .margin(10.0)
                .show(ui, |canvas| {
                    let rect = canvas.rect();
                    assert!(close(rect.width(), 200.0) && close(rect.height(), 100.0));

                    let bottom_left = canvas.to_pixels(0.0, -1.0);
                    let top_right = canvas.to_pixels(10.0, 1.0);
                    assert!(
                        close(bottom_left.x, rect.left()) && close(bottom_left.y, rect.bottom())
                    );
                    assert!(close(top_right.x, rect.right()) && close(top_right.y, rect.top()));

                    let (x, y) = canvas.to_values(canvas.to_pixels(2.5, 0.5));
                    assert!(close(x, 2.5) && close(y, 0.5));
                });
        });
    }
}
