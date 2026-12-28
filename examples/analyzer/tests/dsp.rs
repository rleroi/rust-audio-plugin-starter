//! Tests for the audio side of the plugin. Run them with `cargo test -p analyzer`.
//!
//! There is no "sounds the same as before" test here, as the other examples have: an
//! analyzer has no sound of its own. That the audio passes untouched is tested instead.

use analyzer::dsp::{Analyzer, SCOPE_SAMPLES, Settings};
use dsp_kit::signals;
use dsp_kit::spectrum::SpectrumAnalyzer;
use test_kit::{Conformance, TestHost, on_all_channels};

const SAMPLE_RATE: f32 = 48_000.0;

#[test]
fn conformance() {
    Conformance::effect(Analyzer::default)
        .with_settings("editor open", Settings { watched: true })
        .with_settings("editor closed", Settings { watched: false })
        .run();
}

#[test]
fn the_sound_passes_through_untouched() {
    let input = on_all_channels(&signals::white_noise(7, 0.5, 4_800), 2);
    let output = TestHost::new(SAMPLE_RATE, 128).render(
        &mut Analyzer::default(),
        &Settings::default(),
        &input,
    );
    assert_eq!(output.audio, input);
}

#[test]
fn the_editor_gets_the_latest_sound_and_the_sample_rate() {
    let mut analyzer = Analyzer::default();
    let (scope, sample_rate) = (analyzer.scope(), analyzer.sample_rate());
    assert_eq!(sample_rate.get(), 0.0, "not known before the host has started the audio");

    let tone = signals::sine(1_000.0, 0.5, SAMPLE_RATE, 9_600);
    TestHost::new(SAMPLE_RATE, 256).render(
        &mut analyzer,
        &Settings::default(),
        &on_all_channels(&tone, 2),
    );

    assert_eq!(sample_rate.get(), SAMPLE_RATE);
    let mut latest = vec![0.0; 480];
    assert_eq!(scope.read_latest(&mut latest), 9_600);
    assert_eq!(latest, tone[9_120..], "left and right are the same here, so the mix is too");
}

#[test]
fn what_the_scope_holds_is_enough_to_find_the_tone() {
    // The whole way a sound takes to the display: DSP, scope, spectrum.
    let mut analyzer = Analyzer::default();
    let scope = analyzer.scope();
    let tone = signals::sine(3_000.0, 0.25, SAMPLE_RATE, 9_600);
    TestHost::new(SAMPLE_RATE, 512).render(
        &mut analyzer,
        &Settings::default(),
        &on_all_channels(&tone, 1),
    );

    let mut spectrum = SpectrumAnalyzer::new(SCOPE_SAMPLES);
    let levels = spectrum.analyze(&scope, 0.0);
    let loudest = (0..levels.len()).max_by(|a, b| levels[*a].total_cmp(&levels[*b]));
    assert_eq!(
        loudest.map(|bin| SpectrumAnalyzer::bin_hz(bin, SCOPE_SAMPLES, SAMPLE_RATE)),
        Some(3_000.0)
    );
    assert!((levels[256] + 12.04).abs() < 0.2, "an amplitude of 0.25 is -12 dB: {}", levels[256]);
}

#[test]
fn with_the_editor_closed_nothing_is_copied() {
    let mut analyzer = Analyzer::default();
    let scope = analyzer.scope();
    let input = on_all_channels(&signals::white_noise(7, 0.5, 4_800), 2);
    TestHost::new(SAMPLE_RATE, 128).render(&mut analyzer, &Settings { watched: false }, &input);
    assert_eq!(scope.samples_written(), 0);
}
