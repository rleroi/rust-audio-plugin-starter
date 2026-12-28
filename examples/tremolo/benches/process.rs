//! How much CPU does the DSP need? Run with `cargo xtask bench tremolo`.

use tremolo::dsp::{Settings, Tremolo};

fn main() {
    test_kit::bench::effect("tremolo", Tremolo::default, &Settings::default());
}
