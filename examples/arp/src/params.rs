//! The parameters: everything the user and the host can change.

use crate::dsp::{self, MOST_OCTAVES, Settings};
use nice_plug::prelude::*;
use plugin_kit::params::{
    NoteLength, choice_param, int_param, note_length_param, percent_param_in,
};

#[derive(Params)]
pub struct ArpParams {
    /// How long one step is, as a note length.
    #[id = "rate"]
    pub rate: EnumParam<NoteLength>,

    #[id = "pattern"]
    pub pattern: EnumParam<Pattern>,

    #[id = "octaves"]
    pub octaves: IntParam,

    /// How much of a step its note sounds.
    #[id = "gate"]
    pub gate: FloatParam,
}

/// The choices of the "Pattern" parameter. The `id`s are what a saved project remembers.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    #[id = "up"]
    Up,
    #[id = "down"]
    Down,
    #[id = "up-down"]
    #[name = "Up & down"]
    UpDown,
    #[id = "random"]
    Random,
}

impl Pattern {
    /// The same pattern, as the DSP knows it.
    pub fn dsp(self) -> dsp::Pattern {
        match self {
            Pattern::Up => dsp::Pattern::Up,
            Pattern::Down => dsp::Pattern::Down,
            Pattern::UpDown => dsp::Pattern::UpDown,
            Pattern::Random => dsp::Pattern::Random,
        }
    }
}

impl Default for ArpParams {
    fn default() -> Self {
        Self {
            rate: note_length_param("Rate", NoteLength::Sixteenth),
            pattern: choice_param("Pattern", Pattern::Up),
            octaves: int_param("Octaves", 1, 1..=i32::from(MOST_OCTAVES)),
            gate: percent_param_in("Gate", 0.5, 0.05..=1.0),
        }
    }
}

impl ArpParams {
    /// The current values, in the form the DSP works with.
    pub fn settings(&self) -> Settings {
        Settings {
            rate: self.rate.value().note_value(),
            pattern: self.pattern.value().dsp(),
            octaves: self.octaves.value().clamp(1, i32::from(MOST_OCTAVES)) as u8,
            gate: self.gate.value(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_parameters_and_dsp_agree() {
        assert_eq!(ArpParams::default().settings(), Settings::default());
    }
}
