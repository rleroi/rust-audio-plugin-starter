//! The parameters: everything the user and the host can change.
//!
//! To add one: a field here with an `#[id]`, its starting value in `default`, its value in
//! `settings`, and a control in `editor.rs`.

use crate::dsp::Settings;
use dsp_kit::math::db_to_gain;
use nice_plug::prelude::*;
use plugin_kit::params::{db_param, time_param};

#[derive(Params)]
pub struct TemplateInstrumentParams {
    /// The `id` is how the host remembers a parameter: saved projects and automation refer
    /// to it. Never change it once people use your plugin.
    #[id = "attack"]
    pub attack: FloatParam,

    #[id = "release"]
    pub release: FloatParam,

    #[id = "volume"]
    pub volume: FloatParam,
}

impl Default for TemplateInstrumentParams {
    fn default() -> Self {
        Self {
            // `plugin_kit::params` has builders for the usual kinds of parameter: decibels,
            // Hz, milliseconds, percent, choices, note lengths.
            attack: time_param("Attack", 5.0, 0.1..=2_000.0),
            release: time_param("Release", 200.0, 1.0..=5_000.0),
            volume: db_param("Volume", -6.0, -60.0..=0.0),
        }
    }
}

impl TemplateInstrumentParams {
    /// The current values, in the units the DSP works with. Called before every block of
    /// audio, so keep it cheap.
    pub fn settings(&self) -> Settings {
        Settings {
            attack_ms: self.attack.value(),
            release_ms: self.release.value(),
            volume: db_to_gain(self.volume.value()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_parameters_and_dsp_agree() {
        let (ours, theirs) = (TemplateInstrumentParams::default().settings(), Settings::default());
        // -6 dB is a gain of 0.501: close enough to the half that the DSP starts with.
        assert!((ours.volume - theirs.volume).abs() < 0.002);
        assert_eq!(Settings { volume: theirs.volume, ..ours }, theirs);
    }
}
