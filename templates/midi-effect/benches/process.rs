//! How much CPU does the DSP need? Run with `cargo xtask bench template-midi-effect`.

use template_midi_effect::dsp::{Settings, TemplateMidiEffect};

fn main() {
    test_kit::bench::instrument(
        "template-midi-effect",
        TemplateMidiEffect::default,
        &Settings::default(),
    );
}
