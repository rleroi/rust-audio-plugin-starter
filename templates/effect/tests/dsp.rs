//! Tests for the sound of the plugin. They run the DSP directly: no DAW, no window.
//!
//! Run them with `cargo test -p template-effect`.

use dsp_kit::signals;
use template_effect::dsp::{Settings, TemplateEffect};
use test_kit::{Conformance, TestHost, measure, on_all_channels};

const SAMPLE_RATE: f32 = 48_000.0;

/// The checks every plugin should pass: the same result for every block size, no memory
/// allocation on the audio thread, no NaNs, silence stays silence, and more. Give it the
/// settings where things are most likely to go wrong: the defaults and the extremes.
#[test]
fn conformance() {
    Conformance::effect(TemplateEffect::default)
        .with_settings("default", Settings::default())
        .with_settings("loudest", Settings { gain: 31.6 })
        .with_settings("quietest", Settings { gain: 0.03 })
        .run();
}

/// A test of your own: feed the DSP a signal, look at what comes out.
#[test]
fn half_the_gain_is_six_decibels_less() {
    let input = on_all_channels(&signals::sine(440.0, 0.5, SAMPLE_RATE, 4_800), 2);
    let host = TestHost::new(SAMPLE_RATE, 256);
    let output = host.render(&mut TemplateEffect::default(), &Settings { gain: 0.5 }, &input);

    let change_db = measure::peak_db(&output.audio[0]) - measure::peak_db(&input[0]);
    assert!((change_db + 6.02).abs() < 0.01, "the level changed by {change_db} dB");
}
