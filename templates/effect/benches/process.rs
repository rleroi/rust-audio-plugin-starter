//! How much CPU does the DSP need? Run with `cargo xtask bench template-effect`.

use template_effect::dsp::{Settings, TemplateEffect};

fn main() {
    test_kit::bench::effect("template-effect", TemplateEffect::default, &Settings::default());
}
