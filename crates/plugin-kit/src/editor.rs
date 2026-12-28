//! The plugin's window.
//!
//! A plugin window is an [egui](https://docs.rs/egui) surface that the host embeds in its own
//! window. Setting that up takes a handful of framework types; this module hides them behind
//! one: [`EditorWindow`].
//!
//! ```ignore
//! // lib.rs
//! pub struct MyPlugin {
//!     params: Arc<MyParams>,
//!     window: EditorWindow,
//!     // ...
//! }
//!
//! // in `impl Default`:   window: EditorWindow::new(360, 240),
//! // in `impl Plugin`:
//! type Editor = plugin_kit::Editor;
//!
//! fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Self::Editor> {
//!     let params = self.params.clone();
//!     self.window.editor(move |ui| editor::draw(ui, &params))
//! }
//! ```
//!
//! and `editor.rs` is one function that draws the window, many times per second:
//!
//! ```ignore
//! pub fn draw(ui: &mut egui::Ui, params: &MyParams) {
//!     ui_kit::header(ui, "My plugin", "");
//!     ui_kit::row(ui, |ui| {
//!         plugin_kit::widgets::knob(&params.gain).show(ui);
//!     });
//! }
//! ```
//!
//! ## Rules for the function that draws
//!
//! - It runs on the GUI thread, never on the audio thread. Allocating is fine here.
//! - It must not wait for the audio thread (no locks shared with `process`). Read parameters,
//!   [`dsp_kit::Meter`]s and other lock-free handles.
//! - It gets called again whenever something changes, and has to draw everything each time:
//!   there is no "update this label". That is what makes it short.

use egui::{Context, Id, Ui};
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::LogicalSize;
use nice_plug::prelude::PluginApi;
use nice_plug_egui::baseview::HandlerError;
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier,
    create_egui_editor,
};
use std::sync::Arc;
use ui_kit::Theme;

/// What a plugin names as its `type Editor`.
pub type Editor = EguiEditor<EditorApp>;

/// The window of one plugin instance: how large it is, how it looks, whether it is open.
///
/// Keep one in your plugin struct. See the [module documentation](self) for how it is used.
#[derive(Debug, Clone)]
pub struct EditorWindow {
    state: Arc<EguiEditorState>,
    repaint: RepaintNotifier,
    theme: Theme,
}

impl EditorWindow {
    /// A window of `width` by `height` points. (A point is a pixel on a normal screen and two
    /// on a high-resolution one.)
    pub fn new(width: u32, height: u32) -> Self {
        let size = LogicalSize::new(width as f32, height as f32);
        Self {
            state: EguiEditorState::from_size(size, 1.0),
            repaint: RepaintNotifier::new(),
            theme: Theme::default(),
        }
    }

    /// Use another theme than the default one, for example `Theme::graphite()` or your own.
    #[must_use]
    pub fn with_theme(mut self, theme: Theme) -> Self {
        self.theme = theme;
        self
    }

    /// Is the window on screen right now? Safe to ask from the audio thread, for example to
    /// skip preparing data that only a display needs.
    pub fn is_open(&self) -> bool {
        self.state.is_open()
    }

    /// Ask for the window to be redrawn soon. Safe to call from the audio thread.
    ///
    /// You rarely need this: the window redraws by itself when the user does something or a
    /// parameter changes, and meters keep themselves moving.
    pub fn request_repaint(&self) {
        self.repaint.request_repaint();
    }

    /// Create the editor for the host. `draw` is called for every frame, inside a faceplate
    /// in the theme's colours.
    ///
    /// Call this from [`Plugin::editor`](nice_plug::prelude::Plugin::editor) and move clones
    /// of whatever `draw` needs (the parameters, meters) into it.
    pub fn editor(&self, draw: impl FnMut(&mut Ui) + Send + 'static) -> Option<Editor> {
        let app =
            EditorApp { draw: Box::new(draw), theme: self.theme, repaint: self.repaint.clone() };
        create_egui_editor(self.state.clone(), self.repaint.clone(), EguiNiceSettings::new(), app)
    }
}

/// The glue between the framework's editor and your `draw` function. You never use this type
/// directly: it only shows up in [`Editor`].
pub struct EditorApp {
    draw: Box<dyn FnMut(&mut Ui) + Send>,
    theme: Theme,
    repaint: RepaintNotifier,
}

impl NiceEguiApp for EditorApp {
    /// Called every time the window opens.
    fn build(
        &mut self,
        egui_ctx: Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), HandlerError> {
        self.theme.apply(&egui_ctx);
        // When a widget asks egui for another frame (an animation, a meter, a list that
        // opens), pass that on through the window's own repaint flag, which the window looks
        // at 64 times per second.
        //
        // Why not leave it to the windowing library: on macOS, baseview 0.4.2 loses a request
        // for "the next frame" that is made while a frame is being drawn, which is exactly
        // when egui makes them. The window then only moves when the mouse does.
        let repaint = self.repaint.clone();
        egui_ctx.set_request_repaint_callback(move |_| repaint.request_repaint());
        // The widgets find the host through here: see `host`.
        egui_ctx.data_mut(|data| data.insert_temp(host_id(), Host(nice_gui_ctx)));
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        ui_kit::plate(ui, |ui| (self.draw)(ui));
    }
}

/// The connection to the host, as stored with the window.
#[derive(Clone)]
struct Host(GuiContext);

fn host_id() -> Id {
    Id::unique("plugin-kit-host")
}

/// The connection to the host of the window that `ui` belongs to.
///
/// `None` when the drawing code runs outside a plugin window, for example in a test or a
/// screenshot tool: widgets then draw normally and edits go nowhere.
pub(crate) fn host(ui: &Ui) -> Option<GuiContext> {
    ui.data(|data| data.get_temp::<Host>(host_id())).map(|host| host.0)
}

/// Which plugin format this window is running as: VST3, CLAP or the standalone app. Handy for
/// an "about" line.
pub fn plugin_api(ui: &Ui) -> Option<PluginApi> {
    host(ui).map(|host| host.plugin_api())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_starts_closed_and_makes_an_editor() {
        let window = EditorWindow::new(360, 240).with_theme(Theme::graphite());
        assert!(!window.is_open());
        window.request_repaint();
        assert!(window.editor(|ui| drop(ui.label("hello"))).is_some());
    }

    #[test]
    fn drawing_outside_a_plugin_window_finds_no_host() {
        egui::__run_test_ui(|ui| {
            assert!(host(ui).is_none());
            assert!(plugin_api(ui).is_none());
        });
    }
}
