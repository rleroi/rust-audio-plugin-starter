//! The XY pad: two values under one finger.

use crate::control::OnEdit;
use crate::screen::{Pen, PositionResponse, Screen};
use egui::{Align2, Ui};
use std::borrow::Cow;

/// A pad that controls two values at once: one left to right, one bottom to top. The classic
/// pairing is filter cutoff and resonance.
///
/// Press or drag anywhere on the pad to move the point there; double-click to return to the
/// default position. (This is the one control that jumps to where you click: a pad is meant to
/// be played.)
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::XyPad;
///
/// let (mut cutoff, mut resonance) = (0.5, 0.2); // both normalized: 0.0 ..= 1.0
/// XyPad::new(cutoff, resonance)
///     .labels("Cutoff", "Resonance")
///     .show(ui)
///     .apply_to(&mut cutoff, &mut resonance, (0.5, 0.2));
/// # });
/// ```
///
/// The pad is a dozen lines on top of [`Screen`]: read its source to see how to build your own
/// touch surface.
#[derive(Debug)]
#[must_use = "call `.show(ui)` to draw the pad"]
pub struct XyPad<'a> {
    x: f32,
    y: f32,
    x_label: Cow<'a, str>,
    y_label: Cow<'a, str>,
    size: f32,
    on_edit: OnEdit<'a, PositionResponse>,
}

impl<'a> XyPad<'a> {
    /// A pad showing the point `(x, y)`. Both values must be normalized to `0.0..=1.0`.
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
            x_label: Cow::Borrowed(""),
            y_label: Cow::Borrowed(""),
            size: 150.0,
            on_edit: OnEdit::none(),
        }
    }

    /// The names of the horizontal and the vertical value, shown in the corners of the pad.
    pub fn labels(
        mut self,
        x_label: impl Into<Cow<'a, str>>,
        y_label: impl Into<Cow<'a, str>>,
    ) -> Self {
        self.x_label = x_label.into();
        self.y_label = y_label.into();
        self
    }

    /// Width and height in points.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size.max(60.0);
        self
    }

    /// Call `on_edit` with what the user did, right after drawing.
    ///
    /// This is how a control gets connected to whatever stores its value. For plugin
    /// parameters, `plugin_kit::widgets` sets this up for you.
    pub fn on_edit(mut self, on_edit: impl FnOnce(&Ui, &PositionResponse) + 'a) -> Self {
        self.on_edit = self.on_edit.and(on_edit);
        self
    }

    /// Draw the pad and report what the user did.
    pub fn show(self, ui: &mut Ui) -> PositionResponse {
        let screen = Screen::new().width(self.size).height(self.size).margin(12.0);
        let pad = screen.show(ui, |canvas| {
            let pad = canvas.touch("pad");

            canvas.grid_x(&[0.25, 0.5, 0.75]);
            canvas.grid_y(&[0.25, 0.5, 0.75]);
            canvas.text(1.0, 0.0, Align2::RIGHT_BOTTOM, &self.x_label);
            canvas.text(0.0, 1.0, Align2::LEFT_TOP, &self.y_label);

            // Cross-hairs through the point, then the point itself.
            let hairline = Pen::ghost().color(canvas.theme().trace.gamma_multiply(0.4));
            canvas.vline(self.x, hairline);
            canvas.hline(self.y, hairline);
            canvas.dot(self.x, self.y, Pen::trace().width(4.0));
            pad
        });
        self.on_edit.call(ui, &pad);
        pad
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;
    use egui::vec2;

    #[test]
    fn pressing_moves_the_point_there_and_double_click_resets() {
        let mut stage = Stage::new();
        let (mut x, mut y) = (0.5, 0.5);
        // Shows the pad for one frame, applies what the user did, and returns the report.
        let frame = |stage: &mut Stage, x: &mut f32, y: &mut f32| {
            let mut report = None;
            stage.frame(|ui| {
                let pad = XyPad::new(*x, *y).size(124.0).show(ui);
                pad.apply_to(x, y, (0.1, 0.9));
                report = Some(pad);
            });
            report.unwrap()
        };

        // The pad is 124 wide with a margin of 12: 100 pixels for the full range.
        let center = frame(&mut stage, &mut x, &mut y).response.rect.center();
        stage.press(center + vec2(25.0, 25.0));
        let pressed = frame(&mut stage, &mut x, &mut y);
        assert!(pressed.x.started && pressed.y.started && !pressed.x.ended);
        assert!((x - 0.75).abs() < 1e-4 && (y - 0.25).abs() < 1e-4, "at {x}, {y}");

        // Dragging far outside stops at the edge.
        stage.move_to(center + vec2(-500.0, -500.0));
        let dragged = frame(&mut stage, &mut x, &mut y);
        assert!(!dragged.x.started && !dragged.x.ended);
        assert_eq!((x, y), (0.0, 1.0));
        stage.release(center + vec2(-500.0, -500.0));
        let released = frame(&mut stage, &mut x, &mut y);
        assert!(released.x.ended && released.y.ended && !released.x.started);

        stage.click(center);
        frame(&mut stage, &mut x, &mut y);
        stage.click(center);
        frame(&mut stage, &mut x, &mut y);
        frame(&mut stage, &mut x, &mut y);
        assert_eq!((x, y), (0.1, 0.9));
    }
}
