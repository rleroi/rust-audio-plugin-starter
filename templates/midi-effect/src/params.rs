//! The parameters: everything the user and the host can change.
//!
//! To add one: a field here with an `#[id]`, its starting value in `default`, its value in
//! `settings`, and a control in `editor.rs`.

use crate::dsp::Settings;
use nice_plug::prelude::*;
use plugin_kit::params::int_param;

#[derive(Params)]
pub struct TemplateMidiEffectParams {
    /// The `id` is how the host remembers a parameter: saved projects and automation refer
    /// to it. Never change it once people use your plugin.
    #[id = "semitones"]
    pub semitones: IntParam,
}

impl Default for TemplateMidiEffectParams {
    fn default() -> Self {
        Self {
            // `plugin_kit::params` has builders for the usual kinds of parameter.
            semitones: int_param("Transpose", 0, -24..=24).with_unit(" st"),
        }
    }
}

impl TemplateMidiEffectParams {
    /// The current values, in the units the DSP works with. Called before every block, so
    /// keep it cheap.
    pub fn settings(&self) -> Settings {
        Settings { semitones: self.semitones.value() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_parameters_and_dsp_agree() {
        assert_eq!(TemplateMidiEffectParams::default().settings(), Settings::default());
    }
}
