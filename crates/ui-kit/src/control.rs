//! The behaviour behind every control that edits one value: knobs, sliders, and your own.
//!
//! A control has two halves. How it **behaves** (drag to change, Shift for fine adjustment,
//! double-click to reset, mouse wheel, arrow keys) should be the same everywhere, or a plugin
//! feels inconsistent. How it **looks** is where you want freedom.
//!
//! This module is the behaviour half. To make a control of your own, hand [`Control`] a
//! rectangle, then paint whatever you like into it:
//!
//! ```
//! # egui::__run_test_ui(|ui| {
//! use egui::{Sense, Stroke, vec2};
//! use ui_kit::control::{Control, ControlResponse, Direction};
//! use ui_kit::Theme;
//!
//! /// A bare-bones vertical fader.
//! fn fader(ui: &mut egui::Ui, value: f32) -> ControlResponse {
//!     let (rect, area) = ui.allocate_exact_size(vec2(20.0, 120.0), Sense::hover());
//!     // 1. Behaviour: one line.
//!     let control = Control::new(area.id, value)
//!         .direction(Direction::Vertical)
//!         .travel(rect.height())
//!         .interact(ui, rect);
//!     // 2. Looks: anything.
//!     let theme = Theme::of(ui.ctx());
//!     let y = egui::lerp(rect.bottom()..=rect.top(), value);
//!     ui.painter().vline(rect.center().x, rect.y_range(), Stroke::new(2.0, theme.groove));
//!     ui.painter().hline(rect.x_range(), y, Stroke::new(4.0, theme.ink));
//!     control
//! }
//!
//! let mut level = 0.7;
//! fader(ui, level).apply_to(&mut level, 0.7);
//! # });
//! ```
//!
//! Because the fader returns a [`ControlResponse`], `plugin_kit::widgets::apply` can connect it
//! to a plugin parameter, including automation recording, in one more line.
//!
//! ## Nothing jumps
//!
//! Controls in this crate never jump to where you click. A click in the wrong place on a gain
//! control should not be able to hurt anyone's ears, so values only ever move by dragging,
//! scrolling or typing.

use crate::theme::Theme;
use crate::value_text;
use egui::{
    Align2, CursorIcon, EventFilter, Id, Key, Rect, Response, Sense, TextEdit, Ui, Vec2, vec2,
};

/// Pixels of mouse travel for the full range of a knob.
pub const DEFAULT_TRAVEL: f32 = 200.0;
/// With Shift held, the same movement changes the value ten times less.
pub const FINE_FACTOR: f32 = 0.1;
/// How far the mouse wheel has to turn for the full range, in points. One notch of a wheel is
/// 40 to 50 points, so a notch is about 2 % (0.2 % with Shift).
const WHEEL_TRAVEL: f32 = 2000.0;
/// Wheel distance for one position of a [stepped](Control::stepped) control.
const WHEEL_NOTCH: f32 = 40.0;
/// One press of an arrow key changes the value by this much (a tenth of it with Shift).
const KEY_STEP: f32 = 0.01;
/// Wheel turns and key presses that follow each other within this many seconds count as one
/// movement.
const NUDGE_PAUSE: f64 = 0.6;

/// Which mouse movement changes the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Up increases. For vertical sliders.
    Vertical,
    /// Right increases. For horizontal sliders.
    Horizontal,
    /// Up *and* right increase. For knobs, where people expect either to work.
    Both,
}

/// What a control does with the user's edits besides returning them: see `on_edit` of the
/// controls.
pub(crate) struct OnEdit<'a, R>(Option<Callback<'a, R>>);

/// A function that is told what the user did (`R`) to a control drawn in the given `Ui`.
type Callback<'a, R> = Box<dyn FnOnce(&Ui, &R) + 'a>;

impl<'a, R: 'a> OnEdit<'a, R> {
    pub fn none() -> Self {
        Self(None)
    }

    /// Add a function to call. Functions added earlier are called first.
    pub fn and(self, callback: impl FnOnce(&Ui, &R) + 'a) -> Self {
        match self.0 {
            None => Self(Some(Box::new(callback))),
            Some(first) => Self(Some(Box::new(move |ui: &Ui, response: &R| {
                first(ui, response);
                callback(ui, response);
            }))),
        }
    }

    pub fn call(self, ui: &Ui, response: &R) {
        if let Some(callback) = self.0 {
            callback(ui, response);
        }
    }
}

impl<R> std::fmt::Debug for OnEdit<'_, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "OnEdit(set)" } else { "OnEdit(none)" })
    }
}

/// What the user did to one value during this frame.
///
/// This is the whole protocol between a control and the thing it controls. A plugin parameter
/// needs all of it, because the host records automation between `started` and `ended`; a plain
/// variable only needs [`apply_to`](Self::apply_to).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edit {
    /// The user took hold of the control.
    pub started: bool,
    /// The value the user is asking for.
    pub new_value: Option<f32>,
    /// The user let go.
    pub ended: bool,
    /// The user asked for the default value (double-click or Ctrl/Cmd-click). This is a
    /// complete action of its own, to be carried out after the rest of the edit.
    pub reset: bool,
}

impl Edit {
    /// A change that happens in one go: a click on a switch, a notch of the mouse wheel.
    pub const fn set_now(value: f32) -> Self {
        Self { started: true, new_value: Some(value), ended: true, reset: false }
    }

    /// Did the user do anything at all?
    pub fn is_some(&self) -> bool {
        *self != Self::default()
    }

    /// The same edit with its value converted, for example from a position on a display to
    /// seconds.
    #[must_use]
    pub fn map(self, convert: impl FnOnce(f32) -> f32) -> Self {
        Self { new_value: self.new_value.map(convert), ..self }
    }

    /// Apply the edit to a plain variable. Returns `true` if the variable changed.
    pub fn apply_to(&self, value: &mut f32, default_value: f32) -> bool {
        let before = *value;
        if let Some(new_value) = self.new_value {
            *value = new_value;
        }
        if self.reset {
            *value = default_value;
        }
        *value != before
    }
}

/// What the user did with a control during this frame.
///
/// Controls never change a value themselves. They report, and the caller applies: to a plugin
/// parameter (`plugin_kit::widgets::apply`) or to a plain variable ([`apply_to`](Self::apply_to)).
/// The value of a control is always *normalized*: `0.0` is its minimum, `1.0` its maximum.
#[derive(Debug, Clone)]
pub struct ControlResponse {
    /// The egui response of the control (for tooltips, context menus, hover state).
    pub response: Response,
    /// What the user did to the value.
    pub edit: Edit,
    /// The user typed this into the value field and pressed Enter.
    pub typed: Option<String>,
}

impl ControlResponse {
    /// A response for a control the user did nothing with.
    pub fn idle(response: Response) -> Self {
        Self { response, edit: Edit::default(), typed: None }
    }

    /// Apply what the user did to a plain variable between 0 and 1. Returns `true` if it
    /// changed. Typed text is read as a percentage.
    pub fn apply_to(&self, value: &mut f32, default_value: f32) -> bool {
        let before = *value;
        self.edit.apply_to(value, default_value);
        if let Some(percent) = self.typed.as_deref().and_then(parse_number) {
            *value = (percent / 100.0).clamp(0.0, 1.0);
        }
        *value != before
    }

    /// Apply what the user did to an on/off variable. Returns `true` if it changed.
    pub fn apply_to_bool(&self, value: &mut bool, default_value: bool) -> bool {
        let before = *value;
        if let Some(new_value) = self.edit.new_value {
            *value = new_value >= 0.5;
        }
        if self.edit.reset {
            *value = default_value;
        }
        *value != before
    }

    /// Apply what the user did to a choice between `count` options. Returns `true` if it
    /// changed.
    pub fn apply_to_index(&self, selected: &mut usize, count: usize) -> bool {
        let before = *selected;
        if let Some(new_value) = self.edit.new_value {
            *selected = index_of(new_value, count);
        }
        *selected != before
    }

    /// Is the mouse on the control, or holding it? Use it to highlight the control.
    pub fn is_active(&self) -> bool {
        self.response.hovered() || self.response.dragged()
    }
}

/// The normalized value of option `index` out of `count`: the first is `0.0`, the last `1.0`.
pub fn value_of(index: usize, count: usize) -> f32 {
    if count < 2 { 0.0 } else { index.min(count - 1) as f32 / (count - 1) as f32 }
}

/// Which of `count` options a normalized value stands for. The opposite of [`value_of`].
pub fn index_of(value: f32, count: usize) -> usize {
    if count < 2 { 0 } else { (value.clamp(0.0, 1.0) * (count - 1) as f32).round() as usize }
}

/// The first number in a text like `"-6.5 dB"`.
pub fn parse_number(text: &str) -> Option<f32> {
    let number: String = text
        .trim()
        .chars()
        .take_while(|character| character.is_ascii_digit() || matches!(character, '.' | '-' | '+'))
        .collect();
    number.parse().ok()
}

/// The behaviour of a control. See the [module documentation](self).
#[derive(Debug, Clone, Copy)]
#[must_use = "call `.interact(ui, rect)` to make the control respond to the user"]
pub struct Control {
    id: Id,
    value: f32,
    direction: Direction,
    travel: f32,
    positions: Option<usize>,
    inverted: bool,
}

#[derive(Debug, Clone, Copy)]
struct DragState {
    /// The value when the drag (or its current fine/coarse phase) began.
    anchor: f32,
    /// Mouse travel since then, as a fraction of the full range.
    travelled: f32,
    fine: bool,
}

/// Wheel turns and key presses in quick succession, added up.
#[derive(Debug, Clone, Copy)]
struct NudgeState {
    anchor: f32,
    travelled: f32,
    last_time: f64,
}

impl Control {
    /// Behaviour for a control that currently shows `value` (0 to 1).
    ///
    /// `id` must be unique and stable for this control. The `id` of the `Response` you get
    /// when allocating space for it is a good choice.
    pub fn new(id: Id, value: f32) -> Self {
        Self {
            id,
            value: value.clamp(0.0, 1.0),
            direction: Direction::Both,
            travel: DEFAULT_TRAVEL,
            positions: None,
            inverted: false,
        }
    }

    /// Which mouse movement changes the value. The default is [`Direction::Both`].
    pub fn direction(mut self, direction: Direction) -> Self {
        self.direction = direction;
        self
    }

    /// The mouse distance, in pixels, for the full range. For a slider, use the length of its
    /// track: the handle then follows the mouse exactly.
    pub fn travel(mut self, pixels: f32) -> Self {
        self.travel = pixels.max(1.0);
        self
    }

    /// The control is a switch with `count` positions rather than a continuous value: the
    /// mouse wheel and arrow keys move one position at a time, and values snap.
    pub fn stepped(mut self, count: usize) -> Self {
        self.positions = (count >= 2).then_some(count);
        self
    }

    /// Turn every movement around: up, right and "wheel away from you" *decrease* the value.
    /// For lists that run downwards, where the first option is at the top.
    pub fn inverted(mut self) -> Self {
        self.inverted = true;
        self
    }

    /// Make `rect` respond to the user.
    ///
    /// - Dragging changes the value.
    /// - Shift makes dragging, scrolling and arrow keys ten times finer.
    /// - The mouse wheel changes the value while the pointer is on the control.
    /// - Arrow keys change the value while the control has keyboard focus (Tab).
    /// - Double-click or Ctrl/Cmd-click asks for a reset.
    pub fn interact(self, ui: &Ui, rect: Rect) -> ControlResponse {
        let cursor = match self.direction {
            Direction::Horizontal => CursorIcon::ResizeHorizontal,
            Direction::Vertical | Direction::Both => CursorIcon::ResizeVertical,
        };
        let mut response = ui
            .interact(rect, self.id.with("control"), Sense::click_and_drag())
            .on_hover_and_drag_cursor(cursor);
        let mut edit = Edit::default();
        let fine = ui.input(|input| input.modifiers.shift);
        let sign = if self.inverted { -1.0 } else { 1.0 };

        // --- Dragging ---
        let drag_id = self.id.with("drag");
        let fresh = DragState { anchor: self.value, travelled: 0.0, fine };
        if response.drag_started() {
            edit.started = true;
            ui.data_mut(|data| data.insert_temp(drag_id, fresh));
        }
        if response.dragged() {
            let mut state = ui.data(|data| data.get_temp::<DragState>(drag_id)).unwrap_or(fresh);
            if state.fine != fine {
                // Shift was pressed or released mid-drag. Continue from the current value, so
                // nothing jumps.
                state = fresh;
            }
            let delta = response.drag_delta();
            let pixels = match self.direction {
                Direction::Vertical => -delta.y,
                Direction::Horizontal => delta.x,
                Direction::Both => delta.x - delta.y,
            };
            let range = self.travel / if fine { FINE_FACTOR } else { 1.0 };
            // Measured from where the drag began, not from the current value: a value that
            // snaps to steps would otherwise swallow small movements.
            state.travelled = clamp_travel(state.travelled + sign * pixels / range, state.anchor);
            edit.new_value = self.changed(state.anchor + state.travelled);
            ui.data_mut(|data| data.insert_temp(drag_id, state));
        }
        if response.drag_stopped() {
            edit.ended = true;
            ui.data_mut(|data| data.remove::<DragState>(drag_id));
        }

        // --- Reset ---
        let command_click = response.clicked() && ui.input(|input| input.modifiers.command);
        if response.double_clicked() || command_click {
            edit.reset = true;
        }

        // --- Mouse wheel and arrow keys ---
        let mut nudge = 0.0;
        if response.hovered() && !response.dragged() {
            let scroll = ui.input(|input| input.smooth_scroll_delta);
            // With Shift held, some systems turn a vertical wheel into a horizontal one.
            let points = if scroll.y != 0.0 { scroll.y } else { scroll.x };
            if points != 0.0 {
                // Keep a surrounding scroll area from scrolling as well.
                ui.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
                nudge += match self.positions {
                    Some(count) => points / (WHEEL_NOTCH * (count - 1) as f32),
                    None => points / WHEEL_TRAVEL * if fine { FINE_FACTOR } else { 1.0 },
                };
            }
        }
        if response.has_focus() {
            // Arrow keys would otherwise move the keyboard focus to the next control.
            let keep_arrows = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, keep_arrows));
            let presses = ui.input(|input| {
                let up = input.num_presses(Key::ArrowUp) + input.num_presses(Key::ArrowRight);
                let down = input.num_presses(Key::ArrowDown) + input.num_presses(Key::ArrowLeft);
                up as f32 - down as f32
            });
            nudge += presses
                * match self.positions {
                    Some(count) => 1.0 / (count - 1) as f32,
                    None => KEY_STEP * if fine { FINE_FACTOR } else { 1.0 },
                };
        }
        if nudge != 0.0 && !response.dragged() {
            let nudge_id = self.id.with("nudge");
            let now = ui.input(|input| input.time);
            let mut state = ui
                .data(|data| data.get_temp::<NudgeState>(nudge_id))
                .filter(|state| now - state.last_time < NUDGE_PAUSE)
                .unwrap_or(NudgeState { anchor: self.value, travelled: 0.0, last_time: now });
            state.travelled = clamp_travel(state.travelled + sign * nudge, state.anchor);
            state.last_time = now;
            ui.data_mut(|data| data.insert_temp(nudge_id, state));
            if let Some(new_value) = self.changed(state.anchor + state.travelled) {
                edit = Edit::set_now(new_value);
            }
        }

        if edit.new_value.is_some() || edit.reset {
            response.mark_changed();
        }
        ControlResponse { response, edit, typed: None }
    }

    /// `wanted` snapped to a position if the control is stepped, or `None` if that is the
    /// value the control already has.
    fn changed(&self, wanted: f32) -> Option<f32> {
        let wanted = match self.positions {
            Some(count) => value_of(index_of(wanted, count), count),
            None => wanted.clamp(0.0, 1.0),
        };
        (wanted != self.value).then_some(wanted)
    }
}

/// Keep `anchor + travelled` between 0 and 1, so that after pushing past the end of the range
/// the value responds immediately when the user turns back.
fn clamp_travel(travelled: f32, anchor: f32) -> f32 {
    travelled.clamp(-anchor, 1.0 - anchor)
}

#[derive(Debug, Clone, Default)]
struct Typing {
    text: String,
    needs_focus: bool,
}

/// A value readout that turns into a text field when clicked.
///
/// Shows `text` centred in `rect`. Returns what the user typed when they press Enter. Escape,
/// or a click elsewhere, cancels.
pub fn value_field(ui: &mut Ui, rect: Rect, id: Id, text: &str) -> Option<String> {
    let theme = Theme::of(ui.ctx());
    let state_id = id.with("typing");
    let font = value_text::font();
    let mut typing = ui.data(|data| data.get_temp::<Typing>(state_id));
    let mut typed = None;

    if let Some(state) = &mut typing {
        let edit = ui.put(
            rect,
            TextEdit::singleline(&mut state.text)
                .font(font)
                .align(Align2::CENTER_CENTER)
                .margin(vec2(2.0, 1.0)),
        );
        if state.needs_focus {
            edit.request_focus();
            state.needs_focus = false;
        }
        let (enter, escape) =
            ui.input(|input| (input.key_pressed(Key::Enter), input.key_pressed(Key::Escape)));
        if enter {
            typed = Some(state.text.trim().to_owned());
            typing = None;
        } else if escape || edit.lost_focus() {
            typing = None;
        }
    } else {
        let response =
            ui.interact(rect, id.with("value"), Sense::click()).on_hover_cursor(CursorIcon::Text);
        if response.clicked() {
            typing = Some(Typing { text: text.to_owned(), needs_focus: true });
        }
        if ui.is_rect_visible(rect) {
            let color = if response.hovered() { theme.ink } else { theme.ink_soft };
            value_text::paint(ui.painter(), rect.center(), Align2::CENTER_CENTER, text, color);
        }
    }

    ui.data_mut(|data| match typing {
        Some(state) => {
            data.insert_temp(state_id, state);
        }
        None => data.remove::<Typing>(state_id),
    });
    typed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Stage;
    use egui::{Modifiers, pos2};

    const AREA: Rect = Rect::from_min_max(pos2(100.0, 100.0), pos2(140.0, 140.0));

    /// A control in a fixed place that applies what the user does to `value`.
    fn frame(stage: &mut Stage, value: &mut f32, stepped: Option<usize>) -> Edit {
        let mut edit = Edit::default();
        stage.frame(|ui| {
            let mut control = Control::new(Id::unique("test"), *value);
            if let Some(count) = stepped {
                control = control.stepped(count);
            }
            edit = control.interact(ui, AREA).edit;
        });
        edit.apply_to(value, 0.25);
        edit
    }

    #[test]
    fn parses_the_leading_number_of_a_text() {
        assert_eq!(parse_number("-6.5 dB"), Some(-6.5));
        assert_eq!(parse_number("  50 %"), Some(50.0));
        assert_eq!(parse_number("+3"), Some(3.0));
        assert_eq!(parse_number("loud"), None);
        assert_eq!(parse_number(""), None);
    }

    #[test]
    fn options_map_to_evenly_spread_values_and_back() {
        assert_eq!(value_of(0, 3), 0.0);
        assert_eq!(value_of(1, 3), 0.5);
        assert_eq!(value_of(2, 3), 1.0);
        assert_eq!(value_of(9, 3), 1.0);
        assert_eq!(value_of(0, 1), 0.0);
        for count in 2..12 {
            for index in 0..count {
                assert_eq!(index_of(value_of(index, count), count), index);
            }
        }
        assert_eq!(index_of(0.6, 2), 1);
        assert_eq!(index_of(7.0, 4), 3);
    }

    #[test]
    fn dragging_up_raises_the_value_and_reports_one_gesture() {
        let mut stage = Stage::new();
        let mut value = 0.5;
        let center = AREA.center();

        frame(&mut stage, &mut value, None);
        stage.press(center);
        assert!(!frame(&mut stage, &mut value, None).started, "a press alone is not a drag");

        // 50 of the 200 pixels that make the full range.
        stage.move_to(center - vec2(0.0, 50.0));
        let edit = frame(&mut stage, &mut value, None);
        assert!(edit.started && !edit.ended);
        assert!((value - 0.75).abs() < 1e-4, "value is {value}");

        // Right counts as up.
        stage.move_to(center + vec2(20.0, -50.0));
        let edit = frame(&mut stage, &mut value, None);
        assert!(!edit.started && !edit.ended);
        assert!((value - 0.85).abs() < 1e-4, "value is {value}");

        stage.release(center + vec2(20.0, -50.0));
        let edit = frame(&mut stage, &mut value, None);
        assert!(edit.ended && edit.new_value.is_none());
        assert!((value - 0.85).abs() < 1e-4);
    }

    #[test]
    fn shift_makes_dragging_ten_times_finer_without_a_jump() {
        let mut stage = Stage::new();
        let mut value = 0.5;
        let center = AREA.center();

        frame(&mut stage, &mut value, None);
        stage.press(center);
        frame(&mut stage, &mut value, None);
        stage.move_to(center - vec2(0.0, 40.0));
        frame(&mut stage, &mut value, None);
        assert!((value - 0.7).abs() < 1e-4);

        // Shift goes down: the value stays, further movement is fine.
        stage.modifiers = Modifiers::SHIFT;
        stage.move_to(center - vec2(0.0, 60.0));
        frame(&mut stage, &mut value, None);
        assert!((value - 0.71).abs() < 1e-4, "value is {value}");

        // Shift goes up again: back to coarse, still no jump.
        stage.modifiers = Modifiers::NONE;
        stage.move_to(center - vec2(0.0, 80.0));
        frame(&mut stage, &mut value, None);
        assert!((value - 0.81).abs() < 1e-4, "value is {value}");
    }

    #[test]
    fn dragging_past_the_end_responds_at_once_when_turning_back() {
        let mut stage = Stage::new();
        let mut value = 0.9;
        let center = AREA.center();

        frame(&mut stage, &mut value, None);
        stage.press(center);
        frame(&mut stage, &mut value, None);
        stage.move_to(center - vec2(0.0, 300.0)); // far beyond the maximum
        frame(&mut stage, &mut value, None);
        assert_eq!(value, 1.0);

        stage.move_to(center - vec2(0.0, 280.0)); // 20 pixels back
        frame(&mut stage, &mut value, None);
        assert!((value - 0.9).abs() < 1e-4, "value is {value}");
    }

    #[test]
    fn double_click_asks_for_the_default_value() {
        let mut stage = Stage::new();
        let mut value = 0.8;
        let center = AREA.center();

        frame(&mut stage, &mut value, None);
        stage.click(center);
        let first = frame(&mut stage, &mut value, None);
        assert!(!first.reset);
        stage.click(center);
        let second = frame(&mut stage, &mut value, None);
        assert!(second.reset && !second.started && !second.ended);
        assert_eq!(value, 0.25);
    }

    #[test]
    fn command_click_asks_for_the_default_value() {
        let mut stage = Stage::new();
        let mut value = 0.8;

        frame(&mut stage, &mut value, None);
        stage.modifiers = Modifiers::COMMAND;
        stage.click(AREA.center());
        assert!(frame(&mut stage, &mut value, None).reset);
        assert_eq!(value, 0.25);
    }

    #[test]
    fn the_mouse_wheel_nudges_the_value_while_the_pointer_is_on_the_control() {
        let mut stage = Stage::new();
        let mut value = 0.5;

        frame(&mut stage, &mut value, None);
        stage.move_to(AREA.center());
        frame(&mut stage, &mut value, None);

        stage.scroll(40.0);
        let mut complete_gestures = 0;
        for _ in 0..30 {
            // egui spreads one notch over several frames.
            let edit = frame(&mut stage, &mut value, None);
            if edit.new_value.is_some() {
                assert!(edit.started && edit.ended, "every wheel step is a complete gesture");
                complete_gestures += 1;
            }
        }
        assert!(complete_gestures > 0);
        assert!((value - 0.52).abs() < 2e-3, "value is {value}");

        // Somewhere else, the wheel does nothing.
        stage.move_to(pos2(300.0, 300.0));
        frame(&mut stage, &mut value, None);
        stage.scroll(400.0);
        let before = value;
        for _ in 0..30 {
            frame(&mut stage, &mut value, None);
        }
        assert_eq!(value, before);
    }

    #[test]
    fn a_stepped_control_snaps_and_moves_one_position_per_wheel_notch() {
        let mut stage = Stage::new();
        let mut value = 0.0;
        let center = AREA.center();

        // Dragging 60 of 200 pixels lands on 0.3, which snaps to the nearest of 0, 1/3, 2/3, 1.
        frame(&mut stage, &mut value, Some(4));
        stage.press(center);
        frame(&mut stage, &mut value, Some(4));
        stage.move_to(center - vec2(0.0, 60.0));
        frame(&mut stage, &mut value, Some(4));
        stage.release(center - vec2(0.0, 60.0));
        frame(&mut stage, &mut value, Some(4));
        assert!((value - 1.0 / 3.0).abs() < 1e-5, "value is {value}");

        // One notch: one position up.
        stage.move_to(center);
        frame(&mut stage, &mut value, Some(4));
        stage.scroll(40.0);
        for _ in 0..30 {
            frame(&mut stage, &mut value, Some(4));
        }
        assert!((value - 2.0 / 3.0).abs() < 1e-5, "value is {value}");
    }

    #[test]
    fn arrow_keys_nudge_the_control_that_has_keyboard_focus() {
        let mut stage = Stage::new();
        let mut value = 0.5;

        frame(&mut stage, &mut value, None);
        stage.key(Key::ArrowUp);
        frame(&mut stage, &mut value, None);
        assert_eq!(value, 0.5, "without focus, keys do nothing");

        stage.key(Key::Tab);
        frame(&mut stage, &mut value, None);
        frame(&mut stage, &mut value, None);
        stage.key(Key::ArrowUp);
        let edit = frame(&mut stage, &mut value, None);
        assert!(edit.started && edit.ended);
        assert!((value - 0.51).abs() < 1e-4, "value is {value}");

        stage.key(Key::ArrowLeft);
        stage.key(Key::ArrowLeft);
        frame(&mut stage, &mut value, None);
        assert!((value - 0.49).abs() < 1e-4, "value is {value}");
    }

    #[test]
    fn responses_apply_to_switches_and_choices() {
        let mut stage = Stage::new();
        let mut response = None;
        stage.frame(|ui| {
            response =
                Some(ControlResponse::idle(ui.interact(AREA, Id::unique("x"), Sense::hover())));
        });
        let mut response = response.unwrap();

        let (mut on, mut choice, mut amount) = (false, 0, 0.0);
        assert!(!response.apply_to_bool(&mut on, false));

        response.edit = Edit::set_now(1.0);
        assert!(response.apply_to_bool(&mut on, false) && on);
        assert!(response.apply_to_index(&mut choice, 5) && choice == 4);

        response.edit = Edit { reset: true, ..Edit::default() };
        assert!(response.apply_to_bool(&mut on, false) && !on);

        response.edit = Edit::default();
        response.typed = Some("42 %".to_owned());
        assert!(response.apply_to(&mut amount, 0.0));
        assert!((amount - 0.42).abs() < 1e-6);
    }
}
