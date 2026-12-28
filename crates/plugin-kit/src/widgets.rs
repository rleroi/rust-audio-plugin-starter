//! Controls that are connected to a parameter.
//!
//! Each function here takes a parameter and returns a ready-to-show control from `ui-kit`,
//! already filled in with the parameter's name, value, text and default, and wired up so that
//! moving the control moves the parameter (and the host can record that as automation):
//!
//! ```ignore
//! use plugin_kit::widgets::{knob, toggle};
//!
//! ui_kit::row(ui, |ui| {
//!     knob(&params.cutoff).large().show(ui);
//!     knob(&params.resonance).show(ui);
//!     toggle(&params.bypass).show(ui);
//! });
//! ```
//!
//! What you get back is the ordinary `ui-kit` control, so all its options are there:
//! `.large()`, `.accent(theme.tone)`, `.bipolar()`, `.modulation(..)`, `.label("Other name")`.
//!
//! | Kind of parameter | Usual control |
//! |---|---|
//! | A continuous value | [`knob`], [`slider`] |
//! | On or off | [`toggle`] |
//! | A choice (an `enum`) | [`dropdown`], or [`selector`] for a few short options |
//! | Two values that belong together | [`xy_pad`] |
//!
//! Not sure? [`control`] picks one for you from the type of the parameter.
//!
//! ## Your own controls
//!
//! Anything that reports a [`ControlResponse`] or an [`Edit`] can drive a parameter: call
//! [`apply`], [`apply_edit`] or [`apply_value_edit`] with it. That covers controls you build
//! with [`ui_kit::control`] and handles you drag around on a [`ui_kit::Screen`]:
//!
//! ```ignore
//! let response = my_fader(ui, params.gain.unmodulated_normalized_value());
//! plugin_kit::widgets::apply(ui, &params.gain, &response);
//! ```

use crate::editor::host;
use crate::level::OutputLevel;
use egui::{Response, Ui};
use nice_plug::prelude::{BoolParam, Enum, EnumParam, FloatParam, IntParam, Param, ParamSetter};
use ui_kit::control::{index_of, value_of};
use ui_kit::{ControlResponse, Dropdown, Edit, Knob, LevelMeter, Selector, Slider, Toggle, XyPad};

/// A parameter's modulated value is only shown when it differs from the value by this much.
const VISIBLE_MODULATION: f32 = 1.0e-3;

/// A rotary knob for `param`.
///
/// If the host modulates the parameter (CLAP hosts can), a dot on the ring shows where the
/// value is right now.
pub fn knob<P: Param>(param: &P) -> Knob<'_> {
    let value = param.unmodulated_normalized_value();
    let mut knob = Knob::new(value)
        .label(param.name())
        .value_text(param.normalized_value_to_string(value, true))
        .default_value(param.default_normalized_value())
        .on_edit(move |ui, response| apply(ui, param, response));
    if let Some(positions) = positions(param) {
        knob = knob.stepped(positions);
    }
    let modulated = param.modulated_normalized_value();
    if (modulated - value).abs() > VISIBLE_MODULATION {
        knob = knob.modulated_value(modulated);
    }
    knob
}

/// A slider for `param`: horizontal, or a mixer-style fader with `.vertical()`.
pub fn slider<P: Param>(param: &P) -> Slider<'_> {
    let value = param.unmodulated_normalized_value();
    let mut slider = Slider::new(value)
        .label(param.name())
        .value_text(param.normalized_value_to_string(value, true))
        .default_value(param.default_normalized_value())
        .on_edit(move |ui, response| apply(ui, param, response));
    if let Some(positions) = positions(param) {
        slider = slider.stepped(positions);
    }
    slider
}

/// An on/off switch for `param`. Meant for a `BoolParam`; any other parameter is "on" in the
/// upper half of its range.
pub fn toggle<P: Param>(param: &P) -> Toggle<'_> {
    let value = param.unmodulated_normalized_value();
    Toggle::new(value >= 0.5)
        .label(param.name())
        .value_text(param.normalized_value_to_string(value, false))
        .on_edit(move |ui, response| apply(ui, param, response))
}

/// A drop-down menu with one entry for every value `param` can have. Meant for an
/// `EnumParam`; works for any parameter with steps (a whole number, a switch).
pub fn dropdown<P: Param>(param: &P) -> Dropdown<'_, String> {
    let (selected, options) = options(param);
    Dropdown::new(selected, options)
        .label(param.name())
        .on_edit(move |ui, response| apply(ui, param, response))
}

/// A row of buttons with one for every value `param` can have. For choices with two to five
/// short names; use [`dropdown`] for more.
pub fn selector<P: Param>(param: &P) -> Selector<'_, String> {
    let (selected, options) = options(param);
    Selector::new(selected, options)
        .label(param.name())
        .on_edit(move |ui, response| apply(ui, param, response))
}

/// A pad that moves two parameters at once: `x` from left to right, `y` from bottom to top.
pub fn xy_pad<'a, X: Param, Y: Param>(x: &'a X, y: &'a Y) -> XyPad<'a> {
    XyPad::new(x.unmodulated_normalized_value(), y.unmodulated_normalized_value())
        .labels(x.name(), y.name())
        .on_edit(move |ui, pad| {
            apply_edit(ui, x, pad.x);
            apply_edit(ui, y, pad.y);
        })
}

/// A level meter for the plugin's output. Get the `level` from
/// [`Engine::output_level`](crate::Engine::output_level).
pub fn output_meter(level: &OutputLevel) -> LevelMeter<'static> {
    LevelMeter::new(&level.take()).label("Output")
}

/// Carry out on `param` what the user did to a control: moves, a reset to the default, a
/// typed-in value. The host is told when the user takes hold and lets go, which is what lets
/// it record automation.
pub fn apply<P: Param>(ui: &Ui, param: &P, response: &ControlResponse) {
    apply_edit(ui, param, response.edit);
    let typed = response.typed.as_deref();
    if let Some(value) = typed.and_then(|text| param.string_to_normalized_value(text)) {
        apply_edit(ui, param, Edit::set_now(value));
    }
}

/// Like [`apply`], for a single [`Edit`]: the handles and touch surfaces of a
/// [`ui_kit::Screen`] report those. The edit must be in the parameter's normalized range,
/// `0.0..=1.0`: use [`Edit::map`] to convert from the screen's units.
pub fn apply_edit<P: Param>(ui: &Ui, param: &P, edit: Edit) {
    if !edit.is_some() {
        return;
    }
    if let Some(host) = host(ui) {
        automate(&host.param_setter(), param, edit);
    }
}

/// Like [`apply_edit`], for an edit in the parameter's own units (Hz, dB, ms). That is what a
/// handle reports when the axes of its [`ui_kit::Screen`] are in those units:
///
/// ```ignore
/// // A screen with Hz from left to right and dB from bottom to top.
/// let (hz, db) = (params.frequency.value(), params.gain.value());
/// let handle = canvas.handle("band", hz, db, Movement::Free);
/// apply_value_edit(canvas.ui(), &params.frequency, handle.x);
/// apply_value_edit(canvas.ui(), &params.gain, handle.y);
/// ```
pub fn apply_value_edit(ui: &Ui, param: &FloatParam, edit: Edit) {
    apply_edit(ui, param, edit.map(|value| param.preview_normalized(value)));
}

/// Draw the usual control for a parameter of this type: a knob for numbers, a switch for
/// on/off, a menu for a choice.
pub fn control(ui: &mut Ui, param: &dyn AutoControl) -> Response {
    param.show_control(ui)
}

/// Draw the usual control for each of `params`, side by side.
///
/// The quickest way to a working window:
///
/// ```ignore
/// pub fn draw(ui: &mut egui::Ui, params: &MyParams) {
///     plugin_kit::widgets::controls(ui, &[&params.drive, &params.tone, &params.bypass]);
/// }
/// ```
pub fn controls(ui: &mut Ui, params: &[&dyn AutoControl]) {
    ui_kit::row(ui, |ui| {
        for param in params {
            param.show_control(ui);
        }
    });
}

/// A parameter that knows which control suits it. Implemented for all parameter types; see
/// [`control`] and [`controls`].
pub trait AutoControl {
    /// Draw the control.
    fn show_control(&self, ui: &mut Ui) -> Response;
}

impl AutoControl for FloatParam {
    fn show_control(&self, ui: &mut Ui) -> Response {
        knob(self).show(ui).response
    }
}

impl AutoControl for IntParam {
    fn show_control(&self, ui: &mut Ui) -> Response {
        knob(self).show(ui).response
    }
}

impl AutoControl for BoolParam {
    fn show_control(&self, ui: &mut Ui) -> Response {
        toggle(self).show(ui).response
    }
}

impl<T: Enum + PartialEq> AutoControl for EnumParam<T> {
    fn show_control(&self, ui: &mut Ui) -> Response {
        dropdown(self).show(ui).response
    }
}

/// How many positions a stepped parameter has. `None` for a continuous one.
fn positions<P: Param>(param: &P) -> Option<usize> {
    param.step_count().map(|steps| steps + 1)
}

/// The current position of a stepped parameter and the names of all its positions.
fn options<P: Param>(param: &P) -> (usize, Vec<String>) {
    let count = positions(param).unwrap_or(1);
    let selected = index_of(param.unmodulated_normalized_value(), count);
    let names = (0..count)
        .map(|index| param.normalized_value_to_string(value_of(index, count), false))
        .collect();
    (selected, names)
}

/// Where edits end up: the host's parameter system. A trait, so that tests can listen in.
trait Automation<P: Param> {
    /// The user took hold of the control.
    fn begin(&self, param: &P);
    fn set(&self, param: &P, normalized: f32);
    /// The user let go.
    fn end(&self, param: &P);
}

impl<P: Param> Automation<P> for ParamSetter<'_> {
    fn begin(&self, param: &P) {
        self.begin_set_parameter(param);
    }

    fn set(&self, param: &P, normalized: f32) {
        // Through the plain value, so that stepped parameters land exactly on a step.
        self.set_parameter(param, param.preview_plain(normalized));
    }

    fn end(&self, param: &P) {
        self.end_set_parameter(param);
    }
}

fn automate<P: Param>(target: &impl Automation<P>, param: &P, edit: Edit) {
    if edit.started {
        target.begin(param);
    }
    if let Some(value) = edit.new_value {
        target.set(param, value.clamp(0.0, 1.0));
    }
    if edit.ended {
        target.end(param);
    }
    if edit.reset {
        // A reset is a complete gesture of its own.
        target.begin(param);
        target.set(param, param.default_normalized_value());
        target.end(param);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{bypass_param, db_param, int_param};
    use std::cell::RefCell;

    #[derive(Default)]
    struct Log(RefCell<Vec<String>>);

    impl<P: Param> Automation<P> for Log {
        fn begin(&self, _: &P) {
            self.0.borrow_mut().push("begin".to_owned());
        }

        fn set(&self, _: &P, normalized: f32) {
            self.0.borrow_mut().push(format!("set {normalized:.2}"));
        }

        fn end(&self, _: &P) {
            self.0.borrow_mut().push("end".to_owned());
        }
    }

    fn heard(edits: &[Edit]) -> Vec<String> {
        let gain = db_param("Gain", 0.0, -30.0..=30.0);
        let log = Log::default();
        for edit in edits {
            automate(&log, &gain, *edit);
        }
        log.0.into_inner()
    }

    #[test]
    fn a_drag_is_one_gesture_from_press_to_release() {
        let press = Edit { started: true, ..Edit::default() };
        let moved = |value| Edit { new_value: Some(value), ..Edit::default() };
        let release = Edit { ended: true, ..Edit::default() };
        assert_eq!(
            heard(&[press, moved(0.6), moved(0.7), release]),
            ["begin", "set 0.60", "set 0.70", "end"]
        );
    }

    #[test]
    fn a_click_or_wheel_step_is_a_gesture_of_its_own() {
        assert_eq!(heard(&[Edit::set_now(0.25)]), ["begin", "set 0.25", "end"]);
    }

    #[test]
    fn a_reset_sets_the_default_after_whatever_else_happened() {
        let release_and_reset = Edit { ended: true, reset: true, ..Edit::default() };
        // 0 dB is the middle of -30..30.
        assert_eq!(heard(&[release_and_reset]), ["end", "begin", "set 0.50", "end"]);
    }

    #[test]
    fn values_outside_the_range_are_clamped_and_nothing_means_nothing() {
        assert_eq!(heard(&[Edit::set_now(1.7)]), ["begin", "set 1.00", "end"]);
        assert!(heard(&[Edit::default()]).is_empty());
    }

    #[test]
    fn stepped_parameters_list_their_positions() {
        let voices = int_param("Voices", 3, 1..=4);
        assert_eq!(positions(&voices), Some(4));
        let (selected, names) = options(&voices);
        assert_eq!(names, ["1", "2", "3", "4"]);
        assert_eq!(selected, 2);

        let gain = db_param("Gain", 0.0, -30.0..=30.0);
        assert_eq!(positions(&gain), None, "a continuous parameter has none");

        let (selected, names) = options(&bypass_param());
        assert_eq!((selected, names.len()), (0, 2));
    }

    #[test]
    fn every_kind_of_control_draws_without_a_host() {
        #[derive(Enum, PartialEq)]
        enum Shape {
            Sine,
            Saw,
        }

        let gain = db_param("Gain", 0.0, -30.0..=30.0);
        let voices = int_param("Voices", 3, 1..=4);
        let bypass = bypass_param();
        let shape = EnumParam::new("Shape", Shape::Saw);
        let level = OutputLevel::new();

        egui::__run_test_ui(|ui| {
            knob(&gain).large().show(ui);
            slider(&gain).vertical().show(ui);
            toggle(&bypass).show(ui);
            dropdown(&shape).show(ui);
            selector(&shape).show(ui);
            xy_pad(&gain, &voices).show(ui);
            output_meter(&level).show(ui);
            control(ui, &voices);
            controls(ui, &[&gain, &voices, &bypass, &shape]);
            // Without a host, edits go nowhere - quietly.
            apply_edit(ui, &gain, Edit::set_now(0.3));
        });
        assert_eq!(gain.value(), 0.0);
    }
}
