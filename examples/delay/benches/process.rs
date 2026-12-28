//! How much CPU does the DSP need? Run with `cargo xtask bench delay`.

use delay::dsp::{Delay, Settings};

fn main() {
    test_kit::bench::effect("delay", Delay::default, &Settings::default());
}
