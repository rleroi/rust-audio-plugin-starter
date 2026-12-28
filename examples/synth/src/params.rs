//! The parameters: everything the user and the host can change.

use crate::dsp::{CUTOFF_MODULATION, CUTOFF_OCTAVES, LOWEST_CUTOFF_HZ, Settings, cutoff_hz};
use dsp_kit::adsr::AdsrSettings;
use dsp_kit::math::db_to_gain;
use dsp_kit::osc::Waveform;
use nice_plug::prelude::*;
use plugin_kit::params::{
    choice_param, db_param, factor_param, format_hz, int_param, parse_hz, percent_param, time_param,
};
use std::sync::Arc;

#[derive(Params)]
pub struct SynthParams {
    #[id = "wave"]
    pub wave: EnumParam<Wave>,

    /// In octaves above the lowest cutoff, shown in Hz. See `cutoff_param` below.
    #[id = "cutoff"]
    pub cutoff: FloatParam,

    #[id = "resonance"]
    pub resonance: FloatParam,

    /// How far the envelope opens the filter, in octaves.
    #[id = "env_amount"]
    pub envelope_amount: FloatParam,

    #[id = "attack"]
    pub attack: FloatParam,

    #[id = "decay"]
    pub decay: FloatParam,

    #[id = "sustain"]
    pub sustain: FloatParam,

    #[id = "release"]
    pub release: FloatParam,

    /// How far the pitch wheel bends, in semitones.
    #[id = "bend_range"]
    pub bend_range: IntParam,

    #[id = "volume"]
    pub volume: FloatParam,
}

/// The choices of the "Wave" parameter. The `id`s are what a saved project remembers.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    #[id = "sine"]
    Sine,
    #[id = "triangle"]
    Triangle,
    #[id = "saw"]
    Saw,
    #[id = "square"]
    Square,
}

impl Wave {
    /// The same shape, as the DSP knows it.
    pub fn waveform(self) -> Waveform {
        match self {
            Wave::Sine => Waveform::Sine,
            Wave::Triangle => Waveform::Triangle,
            Wave::Saw => Waveform::Saw,
            Wave::Square => Waveform::Square,
        }
    }
}

/// The longest attack, decay and release, in milliseconds.
pub const LONGEST_MS: f32 = 5_000.0;

/// The filter cutoff: stored in octaves, shown in Hz.
///
/// Why not simply in Hz? Because a CLAP host can modulate this parameter for single voices
/// (that is what `with_poly_modulation_id` switches on), and it does so in fractions of the
/// parameter's range. With the range in octaves, "a tenth of the range" is one octave
/// wherever the knob stands, which is how a filter sweep should sound.
fn cutoff_param(name: &str, default_octaves: f32) -> FloatParam {
    FloatParam::new(name, default_octaves, FloatRange::Linear { min: 0.0, max: CUTOFF_OCTAVES })
        .with_value_to_string(Arc::new(|octaves| format_hz(cutoff_hz(octaves))))
        .with_string_to_value(Arc::new(|text| {
            Some((parse_hz(text)? / LOWEST_CUTOFF_HZ).max(1.0).log2())
        }))
        .with_poly_modulation_id(CUTOFF_MODULATION)
}

impl Default for SynthParams {
    fn default() -> Self {
        let octaves = |name, default, range: std::ops::RangeInclusive<f32>| {
            FloatParam::new(
                name,
                default,
                FloatRange::Linear { min: *range.start(), max: *range.end() },
            )
            .with_unit(" oct")
            .with_step_size(0.1)
        };
        Self {
            wave: choice_param("Wave", Wave::Saw),
            cutoff: cutoff_param("Cutoff", 5.0),
            resonance: factor_param("Resonance", 1.5, 0.5..=20.0),
            envelope_amount: octaves("Env amount", 3.0, -6.0..=6.0),
            attack: time_param("Attack", 5.0, 1.0..=LONGEST_MS),
            decay: time_param("Decay", 200.0, 1.0..=LONGEST_MS),
            sustain: percent_param("Sustain", 0.7),
            release: time_param("Release", 300.0, 1.0..=LONGEST_MS),
            // MPE controllers expect 48: set that in the controller's own preset.
            bend_range: int_param("Bend range", 2, 0..=48).with_unit(" st"),
            volume: db_param("Volume", -6.0, -60.0..=0.0),
        }
    }
}

impl SynthParams {
    /// The envelope, in the form the DSP (and the envelope display) works with.
    pub fn envelope(&self) -> AdsrSettings {
        AdsrSettings {
            attack_ms: self.attack.value(),
            decay_ms: self.decay.value(),
            sustain: self.sustain.value(),
            release_ms: self.release.value(),
        }
    }

    /// The current values, in the form the DSP works with.
    pub fn settings(&self) -> Settings {
        Settings {
            waveform: self.wave.value().waveform(),
            cutoff_octaves: self.cutoff.value(),
            resonance: self.resonance.value(),
            envelope_octaves: self.envelope_amount.value(),
            envelope: self.envelope(),
            bend_semitones: self.bend_range.value() as f32,
            volume: db_to_gain(self.volume.value()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_parameters_and_dsp_agree() {
        let (ours, theirs) = (SynthParams::default().settings(), Settings::default());
        // -6 dB is a gain of 0.501: close enough to the half that the DSP starts with.
        assert!((ours.volume - theirs.volume).abs() < 0.002);
        assert_eq!(Settings { volume: theirs.volume, ..ours }, theirs);
    }

    #[test]
    fn the_cutoff_reads_in_hz_and_can_be_typed_in_hz() {
        let params = SynthParams::default();
        assert_eq!(params.cutoff.to_string(), "640 Hz");
        let typed = params.cutoff.string_to_normalized_value("2.56 kHz");
        assert!(typed.is_some_and(|normalized| (normalized - 0.7).abs() < 1e-4), "{typed:?}");
    }

    #[test]
    fn every_factory_preset_sets_every_parameter() {
        let mut ours: Vec<String> =
            SynthParams::default().param_map().into_iter().map(|(id, _, _)| id).collect();
        ours.sort();
        for (name, json) in crate::editor::FACTORY_PRESETS {
            let ids = plugin_kit::presets::param_ids(json);
            assert_eq!(ids.as_ref(), Some(&ours), "preset \"{name}\"");
        }
    }
}
