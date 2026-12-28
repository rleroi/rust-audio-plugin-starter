//! The parameters: everything the user and the host can change, and one thing that is
//! saved with the project without being a parameter.

use crate::dsp::Settings;
use dsp_kit::math::db_to_gain;
use nice_plug::prelude::*;
use plugin_kit::params::{db_param, int_param, time_param};
use std::sync::Mutex;

#[derive(Params)]
pub struct SamplerParams {
    /// The key that plays the recording at its own pitch.
    #[id = "root"]
    pub root_key: IntParam,

    #[id = "tune"]
    pub tune: FloatParam,

    #[id = "attack"]
    pub attack: FloatParam,

    #[id = "release"]
    pub release: FloatParam,

    #[id = "volume"]
    pub volume: FloatParam,

    /// The file the recording came from. Empty for the built-in sound.
    ///
    /// Not a parameter (a host cannot automate a file name), but `#[persist]` saves it with
    /// the project and with presets all the same. The name in quotes is what the saved
    /// project remembers it by: never change it.
    ///
    /// Only the path is saved, not the audio. A project that moves to another computer
    /// needs the file in the same place there.
    #[persist = "sample-path"]
    pub sample_path: Mutex<String>,
}

impl Default for SamplerParams {
    fn default() -> Self {
        Self {
            // Middle C. (Some DAWs call key 60 "C3", others "C4".)
            root_key: int_param("Root key", 60, 0..=127),
            tune: FloatParam::new("Tune", 0.0, FloatRange::Linear { min: -12.0, max: 12.0 })
                .with_unit(" st")
                .with_step_size(0.01),
            attack: time_param("Attack", 1.0, 0.1..=2_000.0),
            release: time_param("Release", 150.0, 1.0..=5_000.0),
            volume: db_param("Volume", -3.0, -60.0..=6.0),
            sample_path: Mutex::new(String::new()),
        }
    }
}

impl SamplerParams {
    /// The current values, in the form the DSP works with.
    pub fn settings(&self) -> Settings {
        Settings {
            root_key: self.root_key.value().clamp(0, 127) as u8,
            tune_semitones: self.tune.value(),
            attack_ms: self.attack.value(),
            release_ms: self.release.value(),
            volume: db_to_gain(self.volume.value()),
        }
    }

    /// The path of the sample file, as saved with the project.
    pub fn sample_path(&self) -> String {
        self.sample_path.lock().map(|path| path.clone()).unwrap_or_default()
    }

    pub fn set_sample_path(&self, path: &str) {
        if let Ok(mut saved) = self.sample_path.lock() {
            path.clone_into(&mut saved);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_parameters_and_dsp_agree() {
        let (ours, theirs) = (SamplerParams::default().settings(), Settings::default());
        // -3 dB is a gain of 0.708: close enough to the 0.7 that the DSP starts with.
        assert!((ours.volume - theirs.volume).abs() < 0.01);
        assert_eq!(Settings { volume: theirs.volume, ..ours }, theirs);
    }

    #[test]
    fn the_sample_path_is_saved_with_the_project() {
        let params = SamplerParams::default();
        params.set_sample_path("/sounds/kick.wav");
        let saved = params.serialize_fields();
        assert_eq!(saved.get("sample-path").map(String::as_str), Some("\"/sounds/kick.wav\""));

        let reopened = SamplerParams::default();
        reopened.deserialize_fields(&saved);
        assert_eq!(reopened.sample_path(), "/sounds/kick.wav");
    }
}
