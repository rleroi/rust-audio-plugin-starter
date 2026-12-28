//! How much CPU does the DSP need? Run with `cargo xtask bench sampler`.

use sampler::dsp::{Sampler, Settings};

fn main() {
    test_kit::bench::instrument("sampler", Sampler::default, &Settings::default());
}
