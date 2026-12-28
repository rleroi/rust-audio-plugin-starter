//! The parameters: everything the user and the host can change.

use crate::dsp::{Rate, Settings};
use dsp_kit::lfo;
use nice_plug::prelude::*;
use plugin_kit::params::{
    NoteLength, bypass_param, choice_param, freq_param, note_length_param, percent_param,
};

#[derive(Params)]
pub struct TremoloParams {
    #[id = "rate"]
    pub rate: FloatParam,

    /// Follow the tempo of the song instead of `rate`.
    #[id = "sync"]
    pub sync: BoolParam,

    /// The speed when `sync` is on, as a note length.
    #[id = "note"]
    pub note: EnumParam<NoteLength>,

    #[id = "depth"]
    pub depth: FloatParam,

    #[id = "shape"]
    pub shape: EnumParam<Shape>,

    #[id = "bypass"]
    pub bypass: BoolParam,
}

/// The choices of the "Shape" parameter.
///
/// An `enum` parameter needs `#[derive(Enum)]` from the plugin framework. The DSP has its own
/// type for the shape of an LFO and must not depend on the framework, so the parameter gets
/// this small enum of its own and [`TremoloParams::settings`] translates.
///
/// The `id`s are what a saved project remembers: with them you can reorder or rename the
/// choices later without breaking anybody's project.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    #[id = "sine"]
    Sine,
    #[id = "triangle"]
    Triangle,
    #[id = "square"]
    Square,
}

impl Shape {
    /// The same shape, as the DSP knows it.
    pub fn lfo_shape(self) -> lfo::Shape {
        match self {
            Shape::Sine => lfo::Shape::Sine,
            Shape::Triangle => lfo::Shape::Triangle,
            Shape::Square => lfo::Shape::Square,
        }
    }
}

impl Default for TremoloParams {
    fn default() -> Self {
        Self {
            //                 name   default  range in Hz
            rate: freq_param("Rate", 4.0, 0.1..=20.0),
            sync: BoolParam::new("Sync", false),
            note: note_length_param("Note", NoteLength::Eighth),
            //                     name   default as a fraction: 50 %
            depth: percent_param("Depth", 0.5),
            shape: choice_param("Shape", Shape::Sine),
            bypass: bypass_param(),
        }
    }
}

impl TremoloParams {
    /// The current values, in the form the DSP works with.
    pub fn settings(&self) -> Settings {
        Settings {
            rate: if self.sync.value() {
                Rate::Synced(self.note.value().note_value())
            } else {
                Rate::Hz(self.rate.value())
            },
            depth: self.depth.value(),
            shape: self.shape.value().lfo_shape(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_parameters_and_dsp_agree() {
        assert_eq!(TremoloParams::default().settings(), Settings::default());
    }
}
