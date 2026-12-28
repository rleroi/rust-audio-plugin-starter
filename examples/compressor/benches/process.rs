//! How much CPU does the DSP need? Run with `cargo xtask bench compressor`.

use compressor::dsp::{Compressor, Settings};

fn main() {
    test_kit::bench::effect("compressor", Compressor::default, &Settings::default());
}
