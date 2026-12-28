//! How much CPU does the DSP need? Run with `cargo xtask bench template-instrument`.

use template_instrument::dsp::{Settings, TemplateInstrument};

fn main() {
    test_kit::bench::instrument(
        "template-instrument",
        TemplateInstrument::default,
        &Settings::default(),
    );
}
