//! How much CPU does the DSP need? Run with `cargo xtask bench eq`.

use eq::dsp::{Equalizer, Settings};

fn main() {
    let mut settings = Settings::default();
    for (band, gain_db) in settings.bands.iter_mut().zip([6.0, -9.0, 4.0, 8.0]) {
        band.gain_db = gain_db;
    }
    test_kit::bench::effect("eq, four bands", Equalizer::default, &settings);
}
