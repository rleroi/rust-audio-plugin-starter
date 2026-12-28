//! The parameters: everything the user and the host can change.

use crate::dsp;
use dsp_kit::dynamics::GainComputer;
use dsp_kit::math::db_to_gain;
use nice_plug::prelude::*;
use plugin_kit::params::{bypass_param, db_param, factor_param, time_param};

#[derive(Params)]
pub struct CompressorParams {
    /// The level above which the sound is turned down.
    #[id = "threshold"]
    pub threshold: FloatParam,

    /// How strongly: at 4:1, a sound that goes in 4 dB over the threshold comes out 1 dB
    /// over it.
    #[id = "ratio"]
    pub ratio: FloatParam,

    /// How gradually the compression sets in around the threshold.
    #[id = "knee"]
    pub knee: FloatParam,

    #[id = "attack"]
    pub attack: FloatParam,

    #[id = "release"]
    pub release: FloatParam,

    /// Gain after the compression.
    #[id = "makeup"]
    pub makeup: FloatParam,

    /// React to the sidechain input instead of to the sound itself.
    #[id = "sidechain"]
    pub sidechain: BoolParam,

    #[id = "lookahead"]
    pub lookahead: BoolParam,

    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self {
            threshold: db_param("Threshold", -18.0, -60.0..=0.0),
            ratio: factor_param("Ratio", 4.0, 1.0..=20.0).with_unit(":1"),
            knee: db_param("Knee", 6.0, 0.0..=24.0),
            attack: time_param("Attack", 10.0, 0.1..=200.0),
            release: time_param("Release", 120.0, 5.0..=2_000.0),
            makeup: db_param("Makeup", 0.0, 0.0..=24.0),
            sidechain: BoolParam::new("Sidechain", false),
            lookahead: BoolParam::new("Lookahead", false),
            bypass: bypass_param(),
        }
    }
}

impl CompressorParams {
    /// The current values, in the form the DSP wants them.
    pub fn settings(&self) -> dsp::Settings {
        dsp::Settings {
            curve: self.curve(),
            attack_ms: self.attack.value(),
            release_ms: self.release.value(),
            makeup: db_to_gain(self.makeup.value()),
            sidechain: self.sidechain.value(),
            lookahead: self.lookahead.value(),
        }
    }

    /// The curve of the compressor. The DSP turns the sound down with it, and the editor
    /// draws it.
    pub fn curve(&self) -> GainComputer {
        GainComputer {
            threshold_db: self.threshold.value(),
            ratio: self.ratio.value(),
            knee_db: self.knee.value(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_defaults_of_the_dsp() {
        assert_eq!(CompressorParams::default().settings(), dsp::Settings::default());
    }

    #[test]
    fn values_read_the_way_compressors_show_them() {
        let params = CompressorParams::default();
        assert_eq!(params.ratio.to_string(), "4.00:1");
        assert_eq!(params.threshold.to_string(), "-18.0 dB");
        assert_eq!(params.knee.to_string(), "6.0 dB");
    }
}
