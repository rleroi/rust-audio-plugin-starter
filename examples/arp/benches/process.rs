//! How much CPU does the DSP need? Run with `cargo xtask bench arp`.

use arp::dsp::{Arp, Settings};

fn main() {
    test_kit::bench::instrument("arp", Arp::default, &Settings::default());
}
