//! How much CPU does the DSP need? Run with `cargo xtask bench analyzer`.

use analyzer::dsp::{Analyzer, Settings};

fn main() {
    // With the editor open the audio is copied for the display. Closed, there is nothing to do.
    test_kit::bench::effect(
        "analyzer, editor open",
        Analyzer::default,
        &Settings { watched: true },
    );
    test_kit::bench::effect(
        "analyzer, editor closed",
        Analyzer::default,
        &Settings { watched: false },
    );
}
