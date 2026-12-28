//! How much CPU does the DSP need? Run with `cargo xtask bench gain`.

use gain::dsp::{Gain, Settings};

fn main() {
    test_kit::bench::effect("gain", Gain::default, &Settings { gain: 0.5 });
}
