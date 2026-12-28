//! The parameters: everything the user and the host can change.

use crate::dsp::{Curve, Settings};
use dsp_kit::math::db_to_gain;
use dsp_kit::oversample;
use nice_plug::prelude::*;
use plugin_kit::params::{bypass_param, choice_param, db_param, percent_param};

#[derive(Params)]
pub struct SaturatorParams {
    #[id = "drive"]
    pub drive: FloatParam,

    #[id = "shape"]
    pub shape: EnumParam<Shape>,

    #[id = "oversampling"]
    pub oversampling: EnumParam<Oversampling>,

    #[id = "output"]
    pub output: FloatParam,

    #[id = "mix"]
    pub mix: FloatParam,

    #[id = "bypass"]
    pub bypass: BoolParam,
}

/// The choices of the "Shape" parameter.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    #[id = "soft"]
    Soft,
    #[id = "tube"]
    Tube,
    #[id = "hard"]
    Hard,
    #[id = "fold"]
    Fold,
}

impl Shape {
    /// The same choice, as the DSP knows it.
    pub fn curve(self) -> Curve {
        match self {
            Shape::Soft => Curve::Soft,
            Shape::Tube => Curve::Tube,
            Shape::Hard => Curve::Hard,
            Shape::Fold => Curve::Fold,
        }
    }
}

/// The choices of the "Oversampling" parameter.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Oversampling {
    #[id = "off"]
    Off,
    #[id = "2x"]
    #[name = "2x"]
    X2,
    #[id = "4x"]
    #[name = "4x"]
    X4,
}

impl Oversampling {
    /// The same choice, as the DSP knows it.
    pub fn setting(self) -> oversample::Oversampling {
        match self {
            Oversampling::Off => oversample::Oversampling::Off,
            Oversampling::X2 => oversample::Oversampling::X2,
            Oversampling::X4 => oversample::Oversampling::X4,
        }
    }
}

impl Default for SaturatorParams {
    fn default() -> Self {
        Self {
            drive: db_param("Drive", 12.0, 0.0..=36.0),
            shape: choice_param("Shape", Shape::Soft),
            // Switching the oversampling restarts its filters, which can click. So this is a
            // setting, not something to automate: `non_automatable` keeps it out of the
            // host's automation lanes.
            oversampling: choice_param("Oversampling", Oversampling::X2).non_automatable(),
            output: db_param("Output", 0.0, -24.0..=24.0),
            mix: percent_param("Mix", 1.0),
            bypass: bypass_param(),
        }
    }
}

impl SaturatorParams {
    /// The current values, in the form the DSP works with.
    pub fn settings(&self) -> Settings {
        Settings {
            drive: db_to_gain(self.drive.value()),
            curve: self.shape.value().curve(),
            oversampling: self.oversampling.value().setting(),
            output: db_to_gain(self.output.value()),
            mix: self.mix.value(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_parameters_and_dsp_agree() {
        let (params, dsp) = (SaturatorParams::default().settings(), Settings::default());
        assert!((params.drive - dsp.drive).abs() < 0.02, "12 dB is a gain of about 4");
        assert_eq!(Settings { drive: dsp.drive, ..params }, dsp);
    }
}
