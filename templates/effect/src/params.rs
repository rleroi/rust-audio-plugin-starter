//! The parameters: everything the user and the host can change.
//!
//! To add one: a field here with an `#[id]`, its starting value in `default`, its value in
//! `settings`, and a control in `editor.rs`.

use crate::dsp::Settings;
use dsp_kit::math::db_to_gain;
use nice_plug::prelude::*;
use plugin_kit::params::{bypass_param, db_param};

#[derive(Params)]
pub struct TemplateEffectParams {
    /// The `id` is how the host remembers a parameter: saved projects and automation refer
    /// to it. Never change it once people use your plugin.
    #[id = "gain"]
    pub gain: FloatParam,

    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for TemplateEffectParams {
    fn default() -> Self {
        Self {
            // `plugin_kit::params` has builders for the usual kinds of parameter: decibels,
            // Hz, milliseconds, percent, choices, note lengths.
            gain: db_param("Gain", 0.0, -30.0..=30.0),
            bypass: bypass_param(),
        }
    }
}

impl TemplateEffectParams {
    /// The current values, in the units the DSP works with. Called before every block of
    /// audio, so keep it cheap.
    pub fn settings(&self) -> Settings {
        Settings { gain: db_to_gain(self.gain.value()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_parameters_and_dsp_agree() {
        assert_eq!(TemplateEffectParams::default().settings(), Settings::default());
    }
}
