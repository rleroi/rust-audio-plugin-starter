//! The usual channel layouts, ready to use as [`Plugin::AUDIO_IO_LAYOUTS`].
//!
//! The host picks the first layout in the list that it can provide, so each list starts with
//! stereo and falls back to mono.
//!
//! ```
//! # use nice_plug::prelude::AudioIOLayout;
//! const AUDIO_IO_LAYOUTS: &[AudioIOLayout] = plugin_kit::layouts::EFFECT;
//! ```
//!
//! Need something else (surround, several outputs)? Write your own list: it is only a few
//! lines, as the source of this file shows.
//!
//! [`Plugin::AUDIO_IO_LAYOUTS`]: nice_plug::prelude::Plugin::AUDIO_IO_LAYOUTS

use nice_plug::prelude::{AudioIOLayout, NonZeroU32, new_nonzero_u32};

/// An effect: stereo in and out, or mono in and out.
pub const EFFECT: &[AudioIOLayout] = &[
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    },
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(1),
        main_output_channels: NonZeroU32::new(1),
        ..AudioIOLayout::const_default()
    },
];

/// An effect with a sidechain input, such as a compressor that listens to another track.
/// The sidechain arrives in [`ProcessContext::sidechain`](dsp_kit::ProcessContext::sidechain).
pub const EFFECT_WITH_SIDECHAIN: &[AudioIOLayout] = &[
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[new_nonzero_u32(2)],
        ..AudioIOLayout::const_default()
    },
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(1),
        main_output_channels: NonZeroU32::new(1),
        aux_input_ports: &[new_nonzero_u32(1)],
        ..AudioIOLayout::const_default()
    },
];

/// An instrument: no audio input, stereo (or mono) output.
pub const INSTRUMENT: &[AudioIOLayout] = &[
    AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    },
    AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(1),
        ..AudioIOLayout::const_default()
    },
];

/// A MIDI effect: notes in, notes out, no sound of its own.
///
/// It still has an audio output, which stays silent: many hosts refuse plugins without one,
/// and VST3 hosts treat a plugin that takes notes as an instrument anyway.
pub const MIDI_EFFECT: &[AudioIOLayout] = INSTRUMENT;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_list_starts_with_stereo_out() {
        for layouts in [EFFECT, EFFECT_WITH_SIDECHAIN, INSTRUMENT] {
            assert_eq!(layouts[0].main_output_channels, NonZeroU32::new(2));
        }
        assert!(INSTRUMENT.iter().all(|layout| layout.main_input_channels.is_none()));
        assert!(EFFECT_WITH_SIDECHAIN.iter().all(|layout| layout.aux_input_ports.len() == 1));
    }
}
