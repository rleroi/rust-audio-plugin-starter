//! The layout every control shares: the control itself, its label below, its value below that.
//!
//! Because all controls use the same cell, a knob, a switch and a menu placed side by side line
//! up without any layout code.

use crate::theme::{Theme, text};
use crate::value_text;
use egui::{Align2, FontId, Id, Pos2, Rect, Sense, Ui, Vec2, pos2, vec2};

/// Height of the label line.
pub(crate) const LABEL_HEIGHT: f32 = text::LABEL + 4.0;
/// Height of the value line.
pub(crate) const VALUE_HEIGHT: f32 = text::VALUE + 6.0;
/// Distance between the control and its label.
const LABEL_GAP: f32 = 4.0;
/// No cell is narrower than this, however small the control.
const MIN_WIDTH: f32 = 64.0;
/// Free space left and right of the control.
const SIDE_ROOM: f32 = 13.0;
/// Height of the control area of a medium knob. Controls without a natural height of their own
/// (switches, menus) use it too, so that they line up with knobs.
pub(crate) const STANDARD_HEIGHT: f32 = 58.5;
/// Where the centre of a medium knob is in that area, measured up from its bottom edge.
pub(crate) const CENTER_FROM_BOTTOM: f32 = 23.0;

pub(crate) struct Cell {
    pub id: Id,
    /// Everything: control, label and value.
    pub rect: Rect,
    /// Where the control is drawn.
    pub control: Rect,
    /// Where the value is drawn.
    pub value: Rect,
    label_position: Pos2,
}

impl Cell {
    /// Reserve space for a control of `control_size`, with a label and a value line below it.
    pub fn allocate(ui: &mut Ui, control_size: Vec2, label: &str) -> Self {
        let label_width = if label.is_empty() {
            0.0
        } else {
            let font = FontId::proportional(text::LABEL);
            ui.painter().layout_no_wrap(label.to_owned(), font, egui::Color32::PLACEHOLDER).size().x
        };
        let width = MIN_WIDTH.max(control_size.x + 2.0 * SIDE_ROOM).max(label_width + 8.0).ceil();
        let height = control_size.y + LABEL_GAP + LABEL_HEIGHT + VALUE_HEIGHT;

        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let control = Rect::from_center_size(
            pos2(rect.center().x, rect.top() + control_size.y / 2.0),
            control_size,
        );
        let label_position = pos2(rect.center().x, control.bottom() + LABEL_GAP);
        let value = Rect::from_min_size(
            pos2(rect.left(), label_position.y + LABEL_HEIGHT),
            vec2(width, VALUE_HEIGHT),
        );
        Self { id: response.id, rect, control, value, label_position }
    }

    /// A cell for a control that is `size` big and sits where the middle of a knob would be.
    /// Returns the cell and the rectangle of the control.
    pub fn allocate_centered(ui: &mut Ui, size: Vec2, label: &str) -> (Self, Rect) {
        let cell = Self::allocate(ui, vec2(size.x, STANDARD_HEIGHT.max(size.y)), label);
        let center = pos2(
            cell.control.center().x,
            (cell.control.bottom() - CENTER_FROM_BOTTOM).min(cell.control.bottom() - size.y / 2.0),
        );
        let control = Rect::from_center_size(center, size);
        (cell, control)
    }

    pub fn paint_label(&self, ui: &Ui, theme: &Theme, label: &str) {
        ui.painter().text(
            self.label_position,
            Align2::CENTER_TOP,
            label,
            FontId::proportional(text::LABEL),
            theme.ink,
        );
    }

    /// Text on the value line, for controls whose value cannot be typed.
    pub fn paint_value(&self, ui: &Ui, theme: &Theme, value: &str) {
        let center = self.value.center();
        value_text::paint(ui.painter(), center, Align2::CENTER_CENTER, value, theme.ink_soft);
    }
}
