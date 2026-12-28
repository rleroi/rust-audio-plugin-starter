//! The on/off switch.

use crate::cell::Cell;
use crate::control::{ControlResponse, Edit, OnEdit};
use crate::theme::{Theme, mix, text};
use egui::{Align2, Color32, FontId, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use std::borrow::Cow;

const WIDTH: f32 = 34.0;
const HEIGHT: f32 = 18.0;

/// A switch for something that is on or off: bypass, sync, a mode.
///
/// Click it to flip it. By default it takes the same space as a [`Knob`](crate::Knob), with its
/// label below, so the two line up in a row. For a list of settings, use
/// [`inline`](Self::inline).
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::Toggle;
///
/// let mut sync = false;
/// Toggle::new(sync).label("Sync").show(ui).apply_to_bool(&mut sync, false);
/// # });
/// ```
#[derive(Debug)]
#[must_use = "call `.show(ui)` to draw the switch"]
pub struct Toggle<'a> {
    on: bool,
    label: Cow<'a, str>,
    value_text: Option<Cow<'a, str>>,
    accent: Option<Color32>,
    inline: bool,
    on_edit: OnEdit<'a, ControlResponse>,
}

impl<'a> Toggle<'a> {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            label: Cow::Borrowed(""),
            value_text: None,
            accent: None,
            inline: false,
            on_edit: OnEdit::none(),
        }
    }

    /// The name shown with the switch.
    pub fn label(mut self, label: impl Into<Cow<'a, str>>) -> Self {
        self.label = label.into();
        self
    }

    /// The text for the current state. Without it, "On" or "Off" is shown.
    pub fn value_text(mut self, value_text: impl Into<Cow<'a, str>>) -> Self {
        self.value_text = Some(value_text.into());
        self
    }

    /// The colour of the switch when it is on.
    pub fn accent(mut self, accent: Color32) -> Self {
        self.accent = Some(accent);
        self
    }

    /// Put the label to the right of the switch, on one line, and leave out the state text.
    pub fn inline(mut self) -> Self {
        self.inline = true;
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

    /// Draw the switch and report what the user did.
    pub fn show(self, ui: &mut Ui) -> ControlResponse {
        let theme = Theme::of(ui.ctx());
        let label: &str = &self.label;
        let size = vec2(WIDTH, HEIGHT);

        let (id, switch, whole) = if self.inline {
            let font = FontId::proportional(text::LABEL);
            let label_width =
                ui.painter().layout_no_wrap(label.to_owned(), font.clone(), theme.ink).size().x;
            let (whole, area) =
                ui.allocate_exact_size(vec2(WIDTH + 8.0 + label_width, HEIGHT), Sense::hover());
            let switch = Rect::from_min_size(whole.min, size);
            if ui.is_rect_visible(whole) {
                let label_at = pos2(switch.right() + 8.0, whole.center().y);
                ui.painter().text(label_at, Align2::LEFT_CENTER, label, font, theme.ink);
            }
            (area.id, switch, whole)
        } else {
            let (cell, switch) = Cell::allocate_centered(ui, size, label);
            if ui.is_rect_visible(cell.rect) {
                cell.paint_label(ui, &theme, label);
                let state =
                    self.value_text.as_deref().unwrap_or(if self.on { "On" } else { "Off" });
                cell.paint_value(ui, &theme, state);
            }
            (cell.id, switch, cell.rect)
        };

        // Behaviour: a click flips the switch. Inline, the label is part of the click target.
        let target = if self.inline { whole } else { switch.expand(4.0) };
        let mut response = ui.interact(target, id.with("switch"), Sense::click());
        let (enabled, on) = (ui.is_enabled(), self.on);
        response.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, on, label));
        let mut edit = Edit::default();
        if response.clicked() {
            edit = Edit::set_now(if self.on { 0.0 } else { 1.0 });
            response.mark_changed();
        }

        // Looks: a pill with a round thumb that slides across.
        if ui.is_rect_visible(switch) {
            let painter = ui.painter();
            let how_on = ui.ctx().animate_bool_with_time(id.with("slide"), self.on, 0.09);
            let accent = self.accent.unwrap_or(theme.ink);
            let mut track = mix(theme.groove, accent, how_on);
            if response.hovered() {
                track = mix(track, theme.plate, 0.14);
            }
            painter.rect_filled(switch, HEIGHT / 2.0, track);

            let thumb_radius = HEIGHT / 2.0 - 2.5;
            let travel = (switch.left() + HEIGHT / 2.0)..=(switch.right() - HEIGHT / 2.0);
            let thumb = pos2(egui::lerp(travel, how_on), switch.center().y);
            painter.circle_filled(thumb + vec2(0.0, 1.0), thumb_radius + 0.5, theme.shadow());
            painter.circle_filled(thumb, thumb_radius, theme.plate);
            if response.has_focus() {
                painter.rect_stroke(
                    switch.expand(2.5),
                    HEIGHT / 2.0 + 2.5,
                    theme.focus_stroke(),
                    egui::StrokeKind::Outside,
                );
            }
        }

        let control = ControlResponse { response, edit, typed: None };
        self.on_edit.call(ui, &control);
        control
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;

    #[test]
    fn a_click_flips_the_switch_as_one_complete_gesture() {
        for inline in [false, true] {
            let mut stage = Stage::new();
            let mut on = false;
            let mut edits = Vec::new();
            let mut target = Rect::NOTHING;
            let mut frame = |stage: &mut Stage, on: &mut bool| {
                stage.frame(|ui| {
                    let mut toggle = Toggle::new(*on).label("Sync");
                    if inline {
                        toggle = toggle.inline();
                    }
                    let control = toggle.show(ui);
                    target = control.response.rect;
                    control.apply_to_bool(on, false);
                    edits.push(control.edit);
                });
                target
            };

            let target = frame(&mut stage, &mut on);
            stage.click(target.center());
            frame(&mut stage, &mut on);
            assert!(on);
            stage.click(target.center());
            frame(&mut stage, &mut on);
            assert!(!on);

            let changes: Vec<_> = edits.iter().filter(|edit| edit.is_some()).collect();
            assert_eq!(changes.len(), 2);
            assert!(changes.iter().all(|edit| edit.started && edit.ended && !edit.reset));
        }
    }
}
