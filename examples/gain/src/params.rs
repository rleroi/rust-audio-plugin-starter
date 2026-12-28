//! The parameters: everything the user and the host can change.
//!
//! The host stores these values in the project, shows them in its automation lanes and sends
//! changes while the plugin runs. This file declares them, and translates their values into
//! the [`Settings`] the DSP works with.

use crate::dsp::Settings;
use dsp_kit::math::db_to_gain;
use nice_plug::prelude::*;
use plugin_kit::params::{bypass_param, db_param};

#[derive(Params)]
pub struct GainParams {
    /// The `id` is how the host remembers a parameter: saved projects and automation refer to
    /// it. Never change it once people use your plugin. The name of the field and the name on
    /// screen are yours to change at any time.
    #[id = "gain"]
    pub gain: FloatParam,

    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for GainParams {
    fn default() -> Self {
        Self {
            //            name    default  range, all in dB
            gain: db_param("Gain", 0.0, -30.0..=30.0),
            bypass: bypass_param(),
        }
    }
}

impl GainParams {
    /// The current values, in the units the DSP works with.
    ///
    /// The plugin calls this before every block of audio, so keep it cheap.
    pub fn settings(&self) -> Settings {
        Settings {
            // The knob is in decibels because that is how people think about level.
            // The DSP wants the factor to multiply by.
            gain: db_to_gain(self.gain.value()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_settings_leave_the_signal_unchanged() {
        assert_eq!(GainParams::default().settings(), Settings::default());
    }
}
