//! Tests for the sound of the plugin. They run the DSP directly: no DAW, no window.
//!
//! Run them with `cargo test -p template-instrument`.

use dsp_kit::Event;
use template_instrument::dsp::{Settings, TemplateInstrument};
use test_kit::measure::{amplitude_at, peak};
use test_kit::{Conformance, TestHost, silence};

const SAMPLE_RATE: f32 = 48_000.0;

/// The checks every plugin should pass: the same result for every block size, no memory
/// allocation on the audio thread, no NaNs, a tail that ends when it says, and more. Give
/// it the settings where things are most likely to go wrong: the defaults and the extremes.
#[test]
fn conformance() {
    Conformance::instrument(TemplateInstrument::default)
        .with_settings("default", Settings::default())
        .with_settings("slow", Settings { attack_ms: 2_000.0, release_ms: 5_000.0, volume: 1.0 })
        .with_settings(
            "as fast as it gets",
            Settings { attack_ms: 0.0, release_ms: 0.0, volume: 0.1 },
        )
        .run();
}

/// A test of your own: play notes, look at what comes out.
#[test]
fn a_key_plays_its_pitch_and_letting_go_ends_the_note() {
    // A4 (key 69, 440 Hz), held for a fifth of a second.
    let events = vec![Event::note_on(0, 69, 1.0), Event::note_off(9_600, 69)];
    let host = TestHost::new(SAMPLE_RATE, 128).with_events(events);
    let output =
        host.render(&mut TemplateInstrument::default(), &Settings::default(), &silence(2, 48_000));

    let held = &output.audio[0][2_400..9_600];
    assert!(amplitude_at(held, 440.0, SAMPLE_RATE) > 0.2);
    assert!(peak(&output.audio[0][30_000..]) < 1.0e-4, "silent after the release");
    assert_eq!(output.audio[0], output.audio[1]);
}
