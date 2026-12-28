//! Choosing one of several options: a drop-down menu for many, a segmented switch for few.

use crate::cell::Cell;
use crate::control::{Control, ControlResponse, Direction, Edit, OnEdit, value_of};
use crate::theme::{Theme, mix, space, text};
use egui::{
    Align2, FontId, Popup, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use std::borrow::Cow;

const HEIGHT: f32 = 24.0;

/// A menu that opens when clicked. For choices with more than a handful of options, or with
/// long names.
///
/// Besides clicking, the mouse wheel and the arrow keys step through the options: down for
/// the next one, as in the list.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::Dropdown;
///
/// let shapes = ["Sine", "Triangle", "Saw", "Square", "Random"];
/// let mut shape = 2;
/// Dropdown::new(shape, &shapes).label("Shape").show(ui).apply_to_index(&mut shape, shapes.len());
/// # });
/// ```
#[derive(Debug)]
#[must_use = "call `.show(ui)` to draw the menu"]
pub struct Dropdown<'a, S: Clone> {
    selected: usize,
    options: Cow<'a, [S]>,
    label: Cow<'a, str>,
    width: Option<f32>,
    on_edit: OnEdit<'a, ControlResponse>,
}

impl<'a, S: AsRef<str> + Clone> Dropdown<'a, S> {
    /// A menu of `options`, of which number `selected` (counting from 0) is the current one.
    ///
    /// The options can be borrowed (`&["Sine", "Saw"]`) or owned (a `Vec<String>`).
    pub fn new(selected: usize, options: impl Into<Cow<'a, [S]>>) -> Self {
        Self {
            selected,
            options: options.into(),
            label: Cow::Borrowed(""),
            width: None,
            on_edit: OnEdit::none(),
        }
    }

    /// The name shown below the menu.
    pub fn label(mut self, label: impl Into<Cow<'a, str>>) -> Self {
        self.label = label.into();
        self
    }

    /// The width in points. Without it, the menu is as wide as its longest option.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width.max(40.0));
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

    /// Draw the menu and report what the user did.
    pub fn show(self, ui: &mut Ui) -> ControlResponse {
        let theme = Theme::of(ui.ctx());
        let label: &str = &self.label;
        let count = self.options.len();
        let font = FontId::proportional(text::LABEL);
        let width = self.width.unwrap_or_else(|| {
            let widest = self
                .options
                .iter()
                .map(|option| text_width(ui, option.as_ref(), &font))
                .fold(0.0, f32::max);
            (widest + 34.0).clamp(72.0, 180.0).ceil()
        });
        let (cell, button) = Cell::allocate_centered(ui, vec2(width, HEIGHT), label);

        // Behaviour: wheel, keys and dragging step through the options; a click opens the list.
        let mut control = Control::new(cell.id, value_of(self.selected, count))
            .stepped(count)
            .direction(Direction::Vertical)
            .inverted() // the list runs downwards
            .interact(ui, button);
        // A double-click here is someone opening and closing the list, not asking for a reset.
        control.edit.reset &= ui.input(|input| input.modifiers.command);
        let current = self.options.get(self.selected).map_or("", AsRef::as_ref);
        let enabled = ui.is_enabled();
        control.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, enabled, current));

        let mut chosen = None;
        Popup::menu(&control.response).width(button.width()).show(|ui| {
            for (index, option) in self.options.iter().enumerate() {
                if ui.selectable_label(index == self.selected, option.as_ref()).clicked() {
                    chosen = Some(index);
                }
            }
        });
        if let Some(index) = chosen.filter(|index| *index != self.selected) {
            control.edit = Edit::set_now(value_of(index, count));
            control.response.mark_changed();
        }

        // Looks: an engraved outline around the current option, and an arrow.
        if ui.is_rect_visible(cell.rect) {
            let painter = ui.painter();
            let fill =
                if control.is_active() { mix(theme.plate, theme.ink, 0.07) } else { theme.plate };
            painter.rect(
                button,
                space::RADIUS,
                fill,
                Stroke::new(1.0, theme.groove),
                StrokeKind::Inside,
            );
            let text_area = button.shrink2(vec2(9.0, 0.0)).with_max_x(button.right() - 20.0);
            painter.with_clip_rect(text_area).text(
                text_area.left_center(),
                Align2::LEFT_CENTER,
                current,
                font,
                theme.ink,
            );
            let arrow = pos2(button.right() - 12.0, button.center().y + 1.5);
            painter.line(
                vec![arrow + vec2(-3.5, -3.5), arrow, arrow + vec2(3.5, -3.5)],
                Stroke::new(1.5, theme.ink_soft),
            );
            if control.response.has_focus() {
                painter.rect_stroke(
                    button.expand(2.0),
                    space::RADIUS + 2.0,
                    theme.focus_stroke(),
                    StrokeKind::Outside,
                );
            }
            cell.paint_label(ui, &theme, label);
        }
        self.on_edit.call(ui, &control);
        control
    }
}

/// A row of buttons of which exactly one is pressed. For choices with two to five short
/// options, where seeing all of them at once beats opening a menu.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use ui_kit::Selector;
///
/// let modes = ["Low", "Band", "High"];
/// let mut mode = 0;
/// Selector::new(mode, &modes).label("Filter").show(ui).apply_to_index(&mut mode, modes.len());
/// # });
/// ```
#[derive(Debug)]
#[must_use = "call `.show(ui)` to draw the selector"]
pub struct Selector<'a, S: Clone> {
    selected: usize,
    options: Cow<'a, [S]>,
    label: Cow<'a, str>,
    on_edit: OnEdit<'a, ControlResponse>,
}

impl<'a, S: AsRef<str> + Clone> Selector<'a, S> {
    /// A selector for `options`, of which number `selected` (counting from 0) is the current one.
    ///
    /// The options can be borrowed (`&["Low", "High"]`) or owned (a `Vec<String>`).
    pub fn new(selected: usize, options: impl Into<Cow<'a, [S]>>) -> Self {
        Self {
            selected,
            options: options.into(),
            label: Cow::Borrowed(""),
            on_edit: OnEdit::none(),
        }
    }

    /// The name shown below the selector.
    pub fn label(mut self, label: impl Into<Cow<'a, str>>) -> Self {
        self.label = label.into();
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

    /// Draw the selector and report what the user did.
    pub fn show(self, ui: &mut Ui) -> ControlResponse {
        let theme = Theme::of(ui.ctx());
        let label: &str = &self.label;
        let count = self.options.len();
        let font = FontId::proportional(text::LABEL);
        let widths: Vec<f32> = self
            .options
            .iter()
            .map(|option| (text_width(ui, option.as_ref(), &font) + 18.0).max(30.0).ceil())
            .collect();
        let total: f32 = widths.iter().sum();
        let (cell, frame) = Cell::allocate_centered(ui, vec2(total + 2.0, HEIGHT), label);

        let mut response = ui.interact(frame, cell.id.with("selector"), Sense::hover());
        let mut edit = Edit::default();
        let visible = ui.is_rect_visible(cell.rect);
        if visible {
            ui.painter().rect_stroke(
                frame,
                space::RADIUS,
                Stroke::new(1.0, theme.groove),
                StrokeKind::Inside,
            );
            cell.paint_label(ui, &theme, label);
        }

        let mut left = frame.left() + 1.0;
        for (index, (option, width)) in self.options.iter().zip(&widths).enumerate() {
            let segment = Rect::from_min_size(pos2(left, frame.top()), vec2(*width, HEIGHT));
            left += width;
            let is_selected = index == self.selected;
            let segment_response = ui.interact(segment, cell.id.with(index), Sense::click());
            let (enabled, name) = (ui.is_enabled(), option.as_ref());
            segment_response.widget_info(|| {
                WidgetInfo::selected(Role::RadioButton, enabled, is_selected, name)
            });
            if segment_response.clicked() && !is_selected {
                edit = Edit::set_now(value_of(index, count));
                response.mark_changed();
            }
            if visible {
                let painter = ui.painter();
                let pressed = segment.shrink(2.0);
                let text_color = if is_selected {
                    painter.rect_filled(pressed, space::RADIUS - 1.0, theme.ink);
                    theme.plate
                } else {
                    if segment_response.hovered() {
                        let hover = mix(theme.plate, theme.ink, 0.08);
                        painter.rect_filled(pressed, space::RADIUS - 1.0, hover);
                    }
                    theme.ink
                };
                painter.text(
                    segment.center(),
                    Align2::CENTER_CENTER,
                    option.as_ref(),
                    font.clone(),
                    text_color,
                );
                if segment_response.has_focus() {
                    painter.rect_stroke(
                        pressed,
                        space::RADIUS - 1.0,
                        theme.focus_stroke(),
                        StrokeKind::Outside,
                    );
                }
            }
        }

        let control = ControlResponse { response, edit, typed: None };
        self.on_edit.call(ui, &control);
        control
    }
}

fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::PLACEHOLDER).size().x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;
    use egui::Key;

    const OPTIONS: [&str; 4] = ["Sine", "Triangle", "Saw", "Square"];

    #[test]
    fn a_selector_reports_the_clicked_option_once() {
        let mut stage = Stage::new();
        let mut selected = 0;
        let mut frame_rect = Rect::NOTHING;
        let mut changes = 0;
        let mut frame = |stage: &mut Stage, selected: &mut usize| {
            stage.frame(|ui| {
                let control = Selector::new(*selected, &["A", "B", "C", "D"]).show(ui);
                frame_rect = control.response.rect;
                if control.apply_to_index(selected, OPTIONS.len()) {
                    assert!(control.edit.started && control.edit.ended);
                    changes += 1;
                }
            });
            frame_rect
        };

        // The names are equally long, so the four segments are equally wide.
        let frame_rect = frame(&mut stage, &mut selected);
        let segment_width = (frame_rect.width() - 2.0) / 4.0;
        let third = pos2(frame_rect.left() + 1.0 + 2.5 * segment_width, frame_rect.center().y);
        stage.click(third);
        frame(&mut stage, &mut selected);
        assert_eq!(selected, 2);

        // Clicking the option that is already selected is not a change.
        stage.click(third);
        frame(&mut stage, &mut selected);
        frame(&mut stage, &mut selected);
        assert_eq!((selected, changes), (2, 1));
    }

    #[test]
    fn a_dropdown_opens_on_click_and_reports_the_chosen_option() {
        let mut stage = Stage::new();
        let mut selected = 1;
        let mut button = Rect::NOTHING;
        let mut frame = |stage: &mut Stage, selected: &mut usize| {
            stage.frame(|ui| {
                let control = Dropdown::new(*selected, &OPTIONS).label("Shape").show(ui);
                button = control.response.rect;
                control.apply_to_index(selected, OPTIONS.len());
            });
            button
        };

        let button = frame(&mut stage, &mut selected);
        assert!(!Popup::is_any_open(stage.ctx()));
        stage.click(button.center());
        frame(&mut stage, &mut selected);
        frame(&mut stage, &mut selected);
        assert!(Popup::is_any_open(stage.ctx()), "a click opens the list");
        assert_eq!(selected, 1, "opening the list changes nothing");

        // The mouse wheel steps through the options: towards you is down the list.
        stage.key(Key::Escape);
        frame(&mut stage, &mut selected);
        stage.move_to(button.center());
        frame(&mut stage, &mut selected);
        stage.scroll(-40.0);
        for _ in 0..30 {
            frame(&mut stage, &mut selected);
        }
        assert_eq!(selected, 2);
    }
}
