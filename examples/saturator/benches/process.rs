//! How much CPU does the DSP need? Run with `cargo xtask bench saturator`.

use dsp_kit::oversample::Oversampling;
use saturator::dsp::{Saturator, Settings};

fn main() {
    // Oversampling is where the CPU goes: measure each setting.
    for oversampling in [Oversampling::Off, Oversampling::X2, Oversampling::X4] {
        let name = format!("saturator, oversampling {oversampling:?}");
        let settings = Settings { oversampling, ..Settings::default() };
        test_kit::bench::effect(&name, Saturator::default, &settings);
    }
}
