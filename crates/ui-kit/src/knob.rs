//! The rotary knob: the control most plugin parameters end up on.

use crate::cell::Cell;
use crate::control::{self, Control, ControlResponse, OnEdit};
use crate::theme::{Theme, mix};
use egui::{Color32, Pos2, Rect, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2};
use std::borrow::Cow;

/// Where the ring starts: 7:30 on a clock face. Angles grow clockwise, 0 points right.
const START_ANGLE: f32 = 0.75 * std::f32::consts::PI;
/// The ring covers three quarters of a circle and ends at 4:30.
const SWEEP: f32 = 1.5 * std::f32::consts::PI;
const RING_WIDTH: f32 = 3.0;
/// Width of the thin arcs outside the ring, and the distance between them.
const OUTER_ARC_WIDTH: f32 = 2.0;
const OUTER_ARC_PITCH: f32 = 3.5;
const MAX_OUTER_ARCS: usize = 3;
/// Room around the knob for the outer arcs.
const OUTER_ROOM: f32 = 2.0 + MAX_OUTER_ARCS as f32 * OUTER_ARC_PITCH;
/// Up to this many positions, a stepped knob shows a mark for each.
const MAX_POSITION_MARKS: usize = 12;

/// A rotary knob for a value between 0 and 1.
///
/// - **Drag** up or right to increase, down or left to decrease.
/// - Hold **Shift** for fine adjustment.
/// - **Double-click** (or Ctrl/Cmd-click) to return to the default value.
/// - Turn the **mouse wheel**, or use the **arrow keys** after tabbing to the knob.
/// - **Click the number** below the knob to type a value.
///
/// The knob does not change anything by itself. It reports what the user did in a
/// [`ControlResponse`] and you apply it:
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::Knob;
///
/// let mut mix = 0.5; // normalized: 0.0 ..= 1.0
/// Knob::new(mix).label("Mix").show(ui).apply_to(&mut mix, 0.5);
/// # });
/// ```
///
/// In a plugin you rarely call this yourself: `plugin_kit::widgets::knob` connects a knob to a
/// parameter, with the right text, default value and automation recording.
///
/// ## Showing modulation
///
/// Thin arcs outside the ring show what is happening *to* the value: how far an LFO or
/// envelope moves it ([`modulation`](Self::modulation)), an allowed range, anything else
/// ([`outer_arc`](Self::outer_arc)). A dot on the ring shows where the value is right now
/// ([`modulated_value`](Self::modulated_value)).
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// # use ui_kit::{Knob, Theme};
/// let theme = Theme::of(ui.ctx());
/// let (cutoff, lfo_amount, envelope_amount, lfo_now) = (0.4, 0.25, -0.15, 0.1);
/// Knob::new(cutoff)
///     .label("Cutoff")
///     .accent(theme.tone)
///     .modulation(lfo_amount, theme.motion)
///     .modulation(envelope_amount, theme.time)
///     .modulated_value(cutoff + lfo_amount * lfo_now)
///     .show(ui);
/// # });
/// ```
#[derive(Debug)]
#[must_use = "call `.show(ui)` to draw the knob"]
pub struct Knob<'a> {
    value: f32,
    default_value: Option<f32>,
    label: Cow<'a, str>,
    value_text: Option<Cow<'a, str>>,
    diameter: f32,
    accent: Option<Color32>,
    bipolar: bool,
    positions: Option<usize>,
    modulated_value: Option<f32>,
    outer_arcs: [Option<(f32, f32, Color32)>; MAX_OUTER_ARCS],
    on_edit: OnEdit<'a, ControlResponse>,
}

impl<'a> Knob<'a> {
    /// Diameter for secondary controls.
    pub const SMALL: f32 = 34.0;
    /// The default diameter.
    pub const MEDIUM: f32 = 46.0;
    /// Diameter for the one control that matters most.
    pub const LARGE: f32 = 64.0;

    /// A knob showing `value`, which must be normalized to `0.0..=1.0`.
    pub fn new(value: f32) -> Self {
        Self {
            value: value.clamp(0.0, 1.0),
            default_value: None,
            label: Cow::Borrowed(""),
            value_text: None,
            diameter: Self::MEDIUM,
            accent: None,
            bipolar: false,
            positions: None,
            modulated_value: None,
            outer_arcs: [None; MAX_OUTER_ARCS],
            on_edit: OnEdit::none(),
        }
    }

    /// The name shown below the knob.
    pub fn label(mut self, label: impl Into<Cow<'a, str>>) -> Self {
        self.label = label.into();
        self
    }

    /// The value as the user should read it, e.g. `"-6.0 dB"`. Without it, a percentage is shown.
    pub fn value_text(mut self, value_text: impl Into<Cow<'a, str>>) -> Self {
        self.value_text = Some(value_text.into());
        self
    }

    /// The (normalized) value a double-click returns to. Shown as a small notch in the ring.
    pub fn default_value(mut self, default_value: f32) -> Self {
        self.default_value = Some(default_value.clamp(0.0, 1.0));
        self
    }

    /// The size of the knob in points. See [`Knob::SMALL`], [`Knob::MEDIUM`], [`Knob::LARGE`].
    pub fn diameter(mut self, diameter: f32) -> Self {
        self.diameter = diameter.max(16.0);
        self
    }

    /// Shorthand for `.diameter(Knob::SMALL)`.
    pub fn small(self) -> Self {
        self.diameter(Self::SMALL)
    }

    /// Shorthand for `.diameter(Knob::LARGE)`.
    pub fn large(self) -> Self {
        self.diameter(Self::LARGE)
    }

    /// The colour of the lit part of the ring. Use the theme's function colours
    /// ([`Theme::level`], [`Theme::time`], ...) to show what kind of control this is.
    pub fn accent(mut self, accent: Color32) -> Self {
        self.accent = Some(accent);
        self
    }

    /// Light the ring from the centre (12 o'clock) instead of from the left end. For values
    /// that can go both ways: pan, pitch offset, EQ gain.
    pub fn bipolar(mut self) -> Self {
        self.bipolar = true;
        self
    }

    /// The knob is a rotary switch with `count` positions (a waveform selector, a number of
    /// voices) rather than a continuous value.
    pub fn stepped(mut self, count: usize) -> Self {
        self.positions = (count >= 2).then_some(count);
        self
    }

    /// Show how far something moves this value: an arc outside the ring, from the knob's value
    /// to `amount` further (negative amounts go the other way). `amount` is in the knob's
    /// normalized units, so `0.25` is a quarter of the full range.
    ///
    /// Call it once per modulation source, each with its own colour. Up to three are shown.
    pub fn modulation(self, amount: f32, color: Color32) -> Self {
        let value = self.value;
        self.outer_arc(value, value + amount, color)
    }

    /// An arc outside the ring between two (normalized) positions. Up to three are shown,
    /// stacked outwards in the order they were added.
    pub fn outer_arc(mut self, from: f32, to: f32, color: Color32) -> Self {
        if let Some(slot) = self.outer_arcs.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some((from.clamp(0.0, 1.0), to.clamp(0.0, 1.0), color));
        }
        self
    }

    /// Show where the value is right now, after modulation, as a dot on the ring.
    pub fn modulated_value(mut self, modulated_value: f32) -> Self {
        self.modulated_value = Some(modulated_value.clamp(0.0, 1.0));
        self
    }

    /// Call `on_edit` with what the user did, right after drawing.
    ///
    /// This is how a control gets connected to whatever stores its value. For plugin
    /// parameters, `plugin_kit::widgets` sets this up for you.
    pub fn on_edit(mut self, on_edit: impl FnOnce(&Ui, &ControlResponse) + 'a) -> Self {
        self.on_edit = self.on_edit.and(on_edit);
        self
    }

    /// Draw the knob and report what the user did.
    pub fn show(self, ui: &mut Ui) -> ControlResponse {
        let theme = Theme::of(ui.ctx());
        let label: &str = &self.label;
        let control_size = vec2(self.diameter, OUTER_ROOM + self.diameter);
        let cell = Cell::allocate(ui, control_size, label);
        let knob_rect = Rect::from_center_size(
            pos2(cell.control.center().x, cell.control.bottom() - self.diameter / 2.0),
            Vec2::splat(self.diameter),
        );

        // Behaviour.
        let mut behaviour = Control::new(cell.id, self.value);
        if let Some(count) = self.positions {
            behaviour = behaviour.stepped(count);
        }
        let mut control = behaviour.interact(ui, knob_rect);
        let (enabled, value) = (ui.is_enabled(), self.value);
        control.response.widget_info(|| WidgetInfo::slider(enabled, f64::from(value), label));

        let percentage;
        let value_text: &str = match &self.value_text {
            Some(value_text) => value_text,
            None => {
                percentage = format!("{:.0} %", self.value * 100.0);
                &percentage
            }
        };
        control.typed = control::value_field(ui, cell.value, cell.id, value_text);

        // Looks.
        if ui.is_rect_visible(cell.rect) {
            self.paint(ui, &theme, knob_rect, control.is_active(), control.response.has_focus());
            cell.paint_label(ui, &theme, label);
        }
        self.on_edit.call(ui, &control);
        control
    }

    fn paint(&self, ui: &Ui, theme: &Theme, rect: Rect, active: bool, focused: bool) {
        let painter = ui.painter();
        let center = rect.center();
        let ring_radius = rect.width() / 2.0 - RING_WIDTH / 2.0;
        let body_radius = ring_radius - RING_WIDTH / 2.0 - 3.0;
        let accent = self.accent.unwrap_or(theme.ink);
        let angle_of = |value: f32| START_ANGLE + SWEEP * value;

        // The ring: unlit all the way round, lit up to the value.
        painter.line(
            arc(center, ring_radius, angle_of(0.0), angle_of(1.0)),
            Stroke::new(RING_WIDTH, theme.groove),
        );
        let lit_from = if self.bipolar { 0.5 } else { 0.0 };
        if (self.value - lit_from).abs() > 0.002 {
            painter.line(
                arc(center, ring_radius, angle_of(lit_from), angle_of(self.value)),
                Stroke::new(RING_WIDTH, accent),
            );
        }

        // Notches across the ring: the positions of a switch, or the default value.
        let notch = |value: f32, width: f32| {
            let direction = Vec2::angled(angle_of(value));
            painter.line_segment(
                [
                    center + direction * (ring_radius - RING_WIDTH / 2.0 - 0.5),
                    center + direction * (ring_radius + RING_WIDTH / 2.0 + 0.5),
                ],
                Stroke::new(width, theme.plate),
            );
        };
        match self.positions {
            Some(count) if count <= MAX_POSITION_MARKS => {
                for index in 1..count - 1 {
                    notch(control::value_of(index, count), 1.5);
                }
            }
            _ => {
                if let Some(default_value) = self.default_value {
                    notch(default_value, 1.5);
                }
            }
        }

        // Outer arcs: modulation ranges and the like.
        for (index, (from, to, color)) in self.outer_arcs.iter().flatten().enumerate() {
            if (to - from).abs() < 0.002 {
                continue;
            }
            let radius = rect.width() / 2.0 + 1.5 + OUTER_ARC_PITCH * index as f32;
            painter.line(
                arc(center, radius, angle_of(*from), angle_of(*to)),
                Stroke::new(OUTER_ARC_WIDTH, *color),
            );
        }
        if let Some(modulated_value) = self.modulated_value {
            let position = center + Vec2::angled(angle_of(modulated_value)) * ring_radius;
            painter.circle_filled(position, RING_WIDTH, accent);
            painter.circle_stroke(position, RING_WIDTH, Stroke::new(1.0, theme.plate));
        }

        // The body: a soft shadow, the cap (a touch lighter while the mouse is on it), and a
        // rim that catches the light.
        let cap = if active { mix(theme.ink, theme.plate, 0.16) } else { theme.ink };
        painter.circle_filled(center + vec2(0.0, 1.5), body_radius + 0.5, theme.shadow());
        painter.circle_filled(center, body_radius, cap);
        painter.circle_stroke(
            center,
            body_radius - 0.5,
            Stroke::new(1.0, mix(cap, theme.plate, 0.14)),
        );
        if focused {
            painter.circle_stroke(center, body_radius + 1.5, theme.focus_stroke());
        }

        // The pointer.
        let direction = Vec2::angled(angle_of(self.value));
        painter.line_segment(
            [center + direction * (body_radius * 0.36), center + direction * (body_radius * 0.84)],
            Stroke::new((rect.width() / 20.0).clamp(1.75, 3.0), theme.plate),
        );
    }
}

/// Points along a circular arc, close enough together to look round.
pub(crate) fn arc(center: Pos2, radius: f32, from_angle: f32, to_angle: f32) -> Vec<Pos2> {
    let steps = (((to_angle - from_angle).abs() / 0.07).ceil() as usize).max(1);
    (0..=steps)
        .map(|step| {
            let angle = from_angle + (to_angle - from_angle) * step as f32 / steps as f32;
            center + Vec2::angled(angle) * radius
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;
    use std::cell::RefCell;

    #[test]
    fn on_edit_is_told_what_the_user_did() {
        let mut stage = Stage::new();
        let heard = RefCell::new(Vec::new());
        // Draws the knob and returns where it is.
        let draw = |stage: &mut Stage| {
            let mut center = Pos2::ZERO;
            stage.frame(|ui| {
                let response = Knob::new(0.5)
                    .on_edit(|_ui, response| heard.borrow_mut().push(("first", response.edit)))
                    .on_edit(|_ui, response| heard.borrow_mut().push(("second", response.edit)))
                    .show(ui);
                center = response.response.rect.center();
            });
            center
        };
        let center = draw(&mut stage);
        stage.press(center);
        draw(&mut stage);
        stage.move_to(center + vec2(0.0, -50.0));
        draw(&mut stage);

        let heard = heard.borrow();
        let (name, last) = heard.last().copied().expect("called every frame");
        assert_eq!(name, "second", "functions run in the order they were added");
        assert!(last.new_value.is_some_and(|value| value > 0.5), "the drag was reported: {last:?}");
        assert_eq!(heard.len(), 6, "both functions, three frames");
    }

    #[test]
    fn arc_starts_and_ends_where_asked() {
        let points = arc(pos2(10.0, 10.0), 5.0, 0.0, std::f32::consts::FRAC_PI_2);
        let (first, last) = (points[0], points[points.len() - 1]);
        assert!((first - pos2(15.0, 10.0)).length() < 1e-4);
        assert!((last - pos2(10.0, 15.0)).length() < 1e-4);
        assert!(points.len() > 10, "a quarter circle needs enough points to look round");
    }

    #[test]
    fn values_are_clamped_to_the_normalized_range() {
        assert_eq!(Knob::new(2.0).value, 1.0);
        assert_eq!(Knob::new(-1.0).value, 0.0);
        assert_eq!(Knob::new(0.5).default_value(7.0).default_value, Some(1.0));
    }

    #[test]
    fn modulation_is_an_arc_from_the_value_and_at_most_three_are_kept() {
        let knob = Knob::new(0.5)
            .modulation(0.25, Color32::RED)
            .modulation(-0.9, Color32::GREEN)
            .outer_arc(0.1, 0.2, Color32::BLUE)
            .outer_arc(0.3, 0.4, Color32::WHITE);
        assert_eq!(knob.outer_arcs[0], Some((0.5, 0.75, Color32::RED)));
        assert_eq!(knob.outer_arcs[1], Some((0.5, 0.0, Color32::GREEN)));
        assert_eq!(knob.outer_arcs[2], Some((0.1, 0.2, Color32::BLUE)));
    }

    #[test]
    fn dragging_the_knob_changes_the_value_and_double_click_resets_it() {
        let mut stage = Stage::new();
        let mut value = 0.5;
        let mut knob_center = Pos2::ZERO;
        let mut frame = |stage: &mut Stage, value: &mut f32| {
            stage.frame(|ui| {
                let control = Knob::new(*value).label("Drive").default_value(0.2).show(ui);
                knob_center = control.response.rect.center();
                control.apply_to(value, 0.2);
            });
            knob_center
        };

        let center = frame(&mut stage, &mut value);
        stage.press(center);
        frame(&mut stage, &mut value);
        stage.move_to(center - vec2(0.0, 100.0));
        frame(&mut stage, &mut value);
        stage.release(center - vec2(0.0, 100.0));
        frame(&mut stage, &mut value);
        assert_eq!(value, 1.0);

        stage.click(center);
        frame(&mut stage, &mut value);
        stage.click(center);
        frame(&mut stage, &mut value);
        assert_eq!(value, 0.2);
    }
}
