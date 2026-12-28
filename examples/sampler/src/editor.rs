//! The window: the recording with a playhead, a button to load another, the controls, and
//! a keyboard.

use crate::dsp::Sample;
use crate::loader::Library;
use crate::params::SamplerParams;
use dsp_kit::Readout;
use dsp_kit::keys::HeldKeys;
use egui::{RichText, Ui};
use plugin_kit::OutputLevel;
use plugin_kit::widgets::{knob, output_meter};
use std::sync::Arc;
use ui_kit::theme::{space, text};
use ui_kit::{Keyboard, Theme, WaveformView, header, row, sample_ranges, section};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (640, 470);

/// How many columns the picture of the recording has. More than the window is wide.
const OVERVIEW_COLUMNS: usize = 1_200;

/// What the window remembers between frames, and what it shares with the rest.
pub struct View {
    library: Arc<Library>,
    /// The recording that `overview` was made from: to notice when another one is loaded.
    shown: Option<Sample>,
    /// The recording reduced to what a picture needs.
    overview: Vec<(f32, f32)>,
    keyboard: HeldKeys,
    sounding: HeldKeys,
    playhead: Readout,
    /// Asks for the "open file" dialog. The window does not show it itself: that happens
    /// on a background thread, so neither the window nor the audio stalls.
    choose_file: Box<dyn Fn() + Send>,
}

impl View {
    pub fn new(
        library: Arc<Library>,
        keyboard: HeldKeys,
        sounding: HeldKeys,
        playhead: Readout,
        choose_file: impl Fn() + Send + 'static,
    ) -> Self {
        Self {
            library,
            shown: None,
            overview: Vec::new(),
            keyboard,
            sounding,
            playhead,
            choose_file: Box::new(choose_file),
        }
    }

    pub fn draw(&mut self, ui: &mut Ui, params: &SamplerParams, output: &OutputLevel) {
        let theme = Theme::of(ui.ctx());

        header(ui, "Starter Sampler", concat!("v", env!("CARGO_PKG_VERSION")));

        // Another recording was loaded: make its picture, once.
        let loaded = self.library.look(Clone::clone);
        if let Some(loaded) = &loaded
            && !self.shown.as_ref().is_some_and(|shown| Arc::ptr_eq(shown, &loaded.sample))
        {
            self.overview = sample_ranges(loaded.sample.channel(0), OVERVIEW_COLUMNS);
            self.shown = Some(loaded.sample.clone());
        }
        // Recordings that the audio thread is done with are freed here, not there.
        self.library.tidy();

        ui.horizontal(|ui| {
            if ui.button("Load sample").clicked() {
                (self.choose_file)();
            }
            if let Some(loaded) = &loaded {
                ui.label(&loaded.name);
                let length = format!("{:.2} s", loaded.sample.seconds());
                ui.label(RichText::new(length).size(text::SMALL).color(theme.ink_soft));
                if let Some(problem) = &loaded.problem {
                    ui.label(RichText::new(problem).size(text::SMALL).color(theme.meter_clip));
                }
            }
        });
        ui.add_space(space::GAP);

        let playhead = Some(self.playhead.get()).filter(|position| *position >= 0.0);
        WaveformView::new(&self.overview)
            .playhead(playhead)
            .empty_text("Load a sample to play it from the keyboard")
            .height(120.0)
            .show(ui);
        if playhead.is_some() {
            ui.ctx().request_repaint();
        }

        row(ui, |ui| {
            section(ui, "Pitch", |ui| {
                row(ui, |ui| {
                    knob(&params.root_key).accent(theme.tone).show(ui);
                    knob(&params.tune).bipolar().accent(theme.tone).show(ui);
                });
            });
            section(ui, "Envelope", |ui| {
                row(ui, |ui| {
                    knob(&params.attack).accent(theme.time).show(ui);
                    knob(&params.release).accent(theme.time).show(ui);
                });
            });
            section(ui, "Output", |ui| {
                row(ui, |ui| {
                    knob(&params.volume).large().accent(theme.level).show(ui);
                    output_meter(output).label("Peak").show(ui);
                });
            });
        });

        // Four octaves from C2. The dot marks the root key: the recording as it is.
        let sounding = &self.sounding;
        let root_key = params.root_key.value();
        let keys = Keyboard::new(36..=84)
            .lit(|key| sounding.is_down(key))
            .marked(|key| i32::from(key) == root_key)
            .height(64.0)
            .show(ui);
        if let Some(key) = keys.released {
            self.keyboard.set(key, false);
        }
        if let Some(key) = keys.pressed {
            self.keyboard.set(key, true);
        }
    }
}
