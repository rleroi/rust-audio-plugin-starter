//! How much CPU does the DSP need? Run with `cargo xtask bench synth`.

use synth::dsp::{Settings, Synth};

fn main() {
    test_kit::bench::instrument("synth", Synth::default, &Settings::default());
}
