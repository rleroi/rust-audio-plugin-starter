//! The parameters: everything the user and the host can change.
//!
//! The four bands have the same three parameters each. Instead of writing them out four
//! times, there is one small struct for a band, and the plugin has an array of them.

use crate::dsp::{self, BANDS, Band, KINDS, Kind};
use dsp_kit::filters::BUTTERWORTH_Q;
use dsp_kit::math::db_to_gain;
use nice_plug::prelude::*;
use plugin_kit::params::{bypass_param, db_param, factor_param, freq_param};

/// What the bands are called, from low to high.
pub const BAND_NAMES: [&str; BANDS] = ["Low", "Low mid", "High mid", "High"];
/// Where each band starts out, in Hz.
const BAND_FREQUENCIES: [f32; BANDS] = [100.0, 400.0, 2_500.0, 8_000.0];
/// The most a band can add or take away, in dB.
pub const MOST_GAIN_DB: f32 = 18.0;

#[derive(Params)]
pub struct LinearEqParams {
    /// `array` gives every band its own copy of the parameters, and adds the number of the
    /// band to their ids: `freq_1`, `gain_1`, `q_1`, `freq_2` and so on.
    #[nested(array, group = "Band")]
    pub bands: [BandParams; BANDS],

    #[id = "output"]
    pub output: FloatParam,

    #[id = "bypass"]
    pub bypass: BoolParam,
}

/// The parameters of one band.
#[derive(Params)]
pub struct BandParams {
    #[id = "freq"]
    pub frequency: FloatParam,

    #[id = "gain"]
    pub gain: FloatParam,

    /// How narrow the band is.
    #[id = "q"]
    pub q: FloatParam,
}

impl BandParams {
    fn new(index: usize) -> Self {
        // A host shows all parameters in one long list, so each name says which band it is
        // of: "Low mid gain".
        let name = BAND_NAMES[index];
        let q = if KINDS[index] == Kind::Bell { 1.0 } else { BUTTERWORTH_Q };
        Self {
            frequency: freq_param(
                &format!("{name} frequency"),
                BAND_FREQUENCIES[index],
                20.0..=20_000.0,
            ),
            gain: db_param(&format!("{name} gain"), 0.0, -MOST_GAIN_DB..=MOST_GAIN_DB),
            q: factor_param(&format!("{name} Q"), q, 0.3..=10.0),
        }
    }
}

impl Default for LinearEqParams {
    fn default() -> Self {
        Self {
            bands: std::array::from_fn(BandParams::new),
            output: db_param("Output", 0.0, -24.0..=24.0),
            bypass: bypass_param(),
        }
    }
}

impl LinearEqParams {
    /// The current values, in the form the DSP wants them.
    pub fn settings(&self) -> dsp::Settings {
        dsp::Settings {
            bands: self.bands(),
            output: db_to_gain(self.output.value()),
            // `lib.rs` fills this in: only the plugin knows whether its window is open.
            watched: true,
        }
    }

    /// The bands as the DSP wants them. The editor draws its curve from these as well.
    pub fn bands(&self) -> [Band; BANDS] {
        std::array::from_fn(|index| {
            let band = &self.bands[index];
            Band {
                kind: KINDS[index],
                frequency_hz: band.frequency.value(),
                gain_db: band.gain.value(),
                q: band.q.value(),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_defaults_of_the_dsp() {
        assert_eq!(LinearEqParams::default().settings(), dsp::Settings::default());
    }

    #[test]
    fn every_band_has_its_own_parameters() {
        let params = LinearEqParams::default();
        let ids: Vec<String> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(ids.len(), 3 * BANDS + 2);
        for id in ["freq_1", "gain_1", "q_1", "freq_4", "gain_4", "q_4", "output", "bypass"] {
            assert!(ids.iter().any(|known| known == id), "no parameter `{id}` in {ids:?}");
        }
        assert_eq!(params.bands[1].gain.name(), "Low mid gain");
    }
}
