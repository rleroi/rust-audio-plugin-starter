//! Sliders: horizontal for rows of settings, vertical for mixer-style faders.

use crate::cell::Cell;
use crate::control::{self, Control, ControlResponse, Direction, OnEdit};
use crate::theme::{Theme, mix, text};
use crate::value_text;
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use std::borrow::Cow;

const TRACK_WIDTH: f32 = 3.0;
/// The cap is the part you grab. Long side across the track, short side along it.
const CAP_LONG: f32 = 20.0;
const CAP_SHORT: f32 = 11.0;

/// A slider for a value between 0 and 1. Behaves exactly like a [`Knob`](crate::Knob): drag
/// (the cap follows the mouse), Shift for fine adjustment, double-click to reset, mouse wheel,
/// arrow keys, click the number to type.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::Slider;
///
/// let mut mix = 0.5;
/// Slider::new(mix).label("Mix").show(ui).apply_to(&mut mix, 0.5);
///
/// let mut level = 0.8;
/// Slider::new(level).vertical().label("Level").show(ui).apply_to(&mut level, 0.8);
/// # });
/// ```
#[derive(Debug)]
#[must_use = "call `.show(ui)` to draw the slider"]
pub struct Slider<'a> {
    value: f32,
    default_value: Option<f32>,
    label: Cow<'a, str>,
    value_text: Option<Cow<'a, str>>,
    length: Option<f32>,
    vertical: bool,
    accent: Option<Color32>,
    bipolar: bool,
    positions: Option<usize>,
    on_edit: OnEdit<'a, ControlResponse>,
}

impl<'a> Slider<'a> {
    /// A horizontal slider showing `value`, which must be normalized to `0.0..=1.0`.
    pub fn new(value: f32) -> Self {
        Self {
            value: value.clamp(0.0, 1.0),
            default_value: None,
            label: Cow::Borrowed(""),
            value_text: None,
            length: None,
            vertical: false,
            accent: None,
            bipolar: false,
            positions: None,
            on_edit: OnEdit::none(),
        }
    }

    /// Make it a vertical fader. Its label and value go below it, like a knob's, so faders and
    /// knobs line up in a row.
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// The name shown with the slider.
    pub fn label(mut self, label: impl Into<Cow<'a, str>>) -> Self {
        self.label = label.into();
        self
    }

    /// The value as the user should read it, e.g. `"-6.0 dB"`. Without it, a percentage is shown.
    pub fn value_text(mut self, value_text: impl Into<Cow<'a, str>>) -> Self {
        self.value_text = Some(value_text.into());
        self
    }

    /// The (normalized) value a double-click returns to. Shown as a small mark on the track.
    pub fn default_value(mut self, default_value: f32) -> Self {
        self.default_value = Some(default_value.clamp(0.0, 1.0));
        self
    }

    /// The length of the track in points. The default is 160 for a horizontal slider and 96
    /// for a vertical one.
    pub fn length(mut self, length: f32) -> Self {
        self.length = Some(length.max(40.0));
        self
    }

    /// The colour of the lit part of the track.
    pub fn accent(mut self, accent: Color32) -> Self {
        self.accent = Some(accent);
        self
    }

    /// Light the track from the middle instead of from the start. For values that can go both
    /// ways, such as pan.
    pub fn bipolar(mut self) -> Self {
        self.bipolar = true;
        self
    }

    /// The slider is a switch with `count` positions rather than a continuous value.
    pub fn stepped(mut self, count: usize) -> Self {
        self.positions = (count >= 2).then_some(count);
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

    /// Draw the slider and report what the user did.
    pub fn show(self, ui: &mut Ui) -> ControlResponse {
        let theme = Theme::of(ui.ctx());
        let label: &str = &self.label;
        let percentage;
        let value_text: &str = match &self.value_text {
            Some(value_text) => value_text,
            None => {
                percentage = format!("{:.0} %", self.value * 100.0);
                &percentage
            }
        };

        // Where things go.
        let (id, whole, track, value_rect, label_at) = if self.vertical {
            let length = self.length.unwrap_or(96.0);
            let cell = Cell::allocate(ui, vec2(CAP_LONG + 6.0, length), label);
            if ui.is_rect_visible(cell.rect) {
                cell.paint_label(ui, &theme, label);
            }
            (cell.id, cell.rect, cell.control, cell.value, None)
        } else {
            let length = self.length.unwrap_or(160.0);
            let text_height = text::LABEL + 4.0;
            let (whole, area) =
                ui.allocate_exact_size(vec2(length, text_height + CAP_LONG + 2.0), Sense::hover());
            let track = whole.with_min_y(whole.top() + text_height);
            // The value sits at the right end of the label line.
            let value_width = 76.0_f32.min(length / 2.0);
            let value_rect = Rect::from_min_max(
                pos2(whole.right() - value_width, whole.top()),
                pos2(whole.right(), whole.top() + text_height),
            );
            (area.id, whole, track, value_rect, Some(whole.left_top()))
        };

        // Behaviour. The cap travels the track length minus its own size.
        let (direction, travel) = if self.vertical {
            (Direction::Vertical, track.height() - CAP_SHORT)
        } else {
            (Direction::Horizontal, track.width() - CAP_SHORT)
        };
        let mut behaviour = Control::new(id, self.value).direction(direction).travel(travel);
        if let Some(count) = self.positions {
            behaviour = behaviour.stepped(count);
        }
        let mut control = behaviour.interact(ui, track);
        let (enabled, value) = (ui.is_enabled(), self.value);
        control.response.widget_info(|| WidgetInfo::slider(enabled, f64::from(value), label));

        // Looks.
        if ui.is_rect_visible(whole) {
            self.paint(ui, &theme, track, control.is_active(), control.response.has_focus());
            if let Some(label_at) = label_at {
                let font = FontId::proportional(text::LABEL);
                ui.painter().text(label_at, Align2::LEFT_TOP, label, font, theme.ink);
            }
        }
        if self.vertical {
            control.typed = control::value_field(ui, value_rect, id, value_text);
        } else {
            control.typed = right_aligned_value_field(ui, value_rect, id, value_text);
        }
        self.on_edit.call(ui, &control);
        control
    }

    fn paint(&self, ui: &Ui, theme: &Theme, track: Rect, active: bool, focused: bool) {
        let painter = ui.painter();
        let accent = self.accent.unwrap_or(theme.ink);
        let half_cap = CAP_SHORT / 2.0;

        // Positions along the track, from the minimum to the maximum.
        let point_at = |value: f32| {
            if self.vertical {
                let y = egui::lerp((track.bottom() - half_cap)..=(track.top() + half_cap), value);
                pos2(track.center().x, y)
            } else {
                let x = egui::lerp((track.left() + half_cap)..=(track.right() - half_cap), value);
                pos2(x, track.center().y)
            }
        };

        painter
            .line_segment([point_at(0.0), point_at(1.0)], Stroke::new(TRACK_WIDTH, theme.groove));
        let lit_from = if self.bipolar { 0.5 } else { 0.0 };
        if (self.value - lit_from).abs() > 0.002 {
            painter.line_segment(
                [point_at(lit_from), point_at(self.value)],
                Stroke::new(TRACK_WIDTH, accent),
            );
        }

        // Marks beside the track: the positions of a switch, or the default value.
        let across = if self.vertical { vec2(1.0, 0.0) } else { vec2(0.0, 1.0) };
        let mark = |value: f32| {
            let on_track = point_at(value);
            painter.line_segment(
                [on_track + across * 5.0, on_track + across * 9.0],
                Stroke::new(1.0, theme.ink_soft),
            );
            painter.line_segment(
                [on_track - across * 5.0, on_track - across * 9.0],
                Stroke::new(1.0, theme.ink_soft),
            );
        };
        match self.positions {
            Some(count) if count <= 12 => {
                (0..count).for_each(|index| mark(control::value_of(index, count)));
            }
            _ => {
                if let Some(default_value) = self.default_value {
                    mark(default_value);
                }
            }
        }

        // The cap: a shadow, the body, and a line across it that shows the exact position.
        let cap_size =
            if self.vertical { vec2(CAP_LONG, CAP_SHORT) } else { vec2(CAP_SHORT, CAP_LONG) };
        let cap = Rect::from_center_size(point_at(self.value), cap_size);
        let fill = if active { mix(theme.ink, theme.plate, 0.16) } else { theme.ink };
        painter.rect_filled(cap.translate(vec2(0.0, 1.5)), 2.5, theme.shadow());
        painter.rect_filled(cap, 2.5, fill);
        painter.rect_stroke(
            cap,
            2.5,
            Stroke::new(1.0, mix(fill, theme.plate, 0.14)),
            StrokeKind::Inside,
        );
        let half_line = across * (CAP_LONG / 2.0 - 3.0);
        painter.line_segment(
            [cap.center() - half_line, cap.center() + half_line],
            Stroke::new(1.75, theme.plate),
        );
        if focused {
            painter.rect_stroke(cap.expand(2.0), 4.0, theme.focus_stroke(), StrokeKind::Outside);
        }
    }
}

/// Like [`control::value_field`], but the readout hugs the right edge.
fn right_aligned_value_field(ui: &mut Ui, rect: Rect, id: egui::Id, value: &str) -> Option<String> {
    // Reserve only as much room as the text needs, so the click target is the text itself.
    let width = value_text::width(ui.painter(), value);
    let fitted = rect.with_min_x((rect.right() - width - 4.0).max(rect.left()));
    control::value_field(ui, fitted, id, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;

    #[test]
    fn the_cap_follows_the_mouse_exactly() {
        for vertical in [false, true] {
            let mut stage = Stage::new();
            let mut value = 0.25;
            let mut track = Rect::NOTHING;
            let mut frame = |stage: &mut Stage, value: &mut f32| {
                stage.frame(|ui| {
                    let mut slider = Slider::new(*value).length(111.0).label("Mix");
                    if vertical {
                        slider = slider.vertical();
                    }
                    let control = slider.show(ui);
                    track = control.response.rect;
                    control.apply_to(value, 0.0);
                });
                track
            };

            // The cap travels 100 pixels: the 111 of the track minus its own 11.
            let start = frame(&mut stage, &mut value).center();
            let towards_more = if vertical { vec2(0.0, -50.0) } else { vec2(50.0, 0.0) };
            stage.press(start);
            frame(&mut stage, &mut value);
            stage.move_to(start + towards_more);
            frame(&mut stage, &mut value);
            assert!((value - 0.75).abs() < 1e-4, "vertical: {vertical}, value: {value}");
        }
    }
}
