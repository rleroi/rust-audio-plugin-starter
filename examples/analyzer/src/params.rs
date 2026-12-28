//! The parameters: everything the user and the host can change.
//!
//! Both of these only change what the editor shows. They are parameters all the same, so
//! that the host saves them with the project.

use nice_plug::prelude::*;
use plugin_kit::params::choice_param;

#[derive(Params)]
pub struct AnalyzerParams {
    /// How fast the display falls back after a sound.
    #[id = "speed"]
    pub speed: EnumParam<Speed>,

    /// Hold the display still, to have a good look.
    #[id = "freeze"]
    pub freeze: BoolParam,
}

/// The choices of the "Speed" parameter.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    #[id = "slow"]
    Slow,
    #[id = "medium"]
    Medium,
    #[id = "fast"]
    Fast,
}

impl Speed {
    /// How fast the levels fall, in dB per second.
    pub fn fall_db_per_second(self) -> f32 {
        match self {
            Speed::Slow => 12.0,
            Speed::Medium => 36.0,
            Speed::Fast => 96.0,
        }
    }
}

impl Default for AnalyzerParams {
    fn default() -> Self {
        Self {
            speed: choice_param("Speed", Speed::Medium),
            freeze: BoolParam::new("Freeze", false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_faster_speed_falls_faster() {
        assert!(Speed::Slow.fall_db_per_second() < Speed::Medium.fall_db_per_second());
        assert!(Speed::Medium.fall_db_per_second() < Speed::Fast.fall_db_per_second());
    }
}
