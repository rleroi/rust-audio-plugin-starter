//! Tests for the sound of the plugin. They run the DSP directly: no DAW, no plugin, no window.
//!
//! Run them with `cargo test -p gain`.

use dsp_kit::math::db_to_gain;
use dsp_kit::signals;
use gain::dsp::{Gain, Settings};
use test_kit::{Conformance, TestHost, golden, measure, on_all_channels};

const SAMPLE_RATE: f32 = 48_000.0;

/// The checks every plugin should pass: the same result for every block size, no memory
/// allocation on the audio thread, no NaNs, silence stays silence, and more. Give it the
/// settings where things are most likely to go wrong.
#[test]
fn conformance() {
    Conformance::effect(Gain::default)
        .with_settings("unchanged", Settings::default())
        .with_settings("loudest", Settings { gain: db_to_gain(30.0) })
        .with_settings("quietest", Settings { gain: db_to_gain(-30.0) })
        .run();
}

#[test]
fn six_decibels_down_is_half_the_amplitude() {
    let input = on_all_channels(&signals::sine(440.0, 0.5, SAMPLE_RATE, 4800), 2);
    let settings = Settings { gain: db_to_gain(-6.0) };

    let output = TestHost::new(SAMPLE_RATE, 256).render(&mut Gain::default(), &settings, &input);

    let change_db = measure::peak_db(&output.audio[0]) - measure::peak_db(&input[0]);
    assert!((change_db + 6.0).abs() < 0.01, "level changed by {change_db} dB");
    assert_eq!(output.audio[0], output.audio[1], "left and right are treated the same");
}

#[test]
fn a_sudden_change_of_gain_does_not_click() {
    // A constant signal makes any step in the gain directly visible in the output.
    let input = on_all_channels(&signals::constant(1.0, 9600), 1);
    // Automation: the gain drops from 1 to 0.1 a tenth of a second in.
    let settings_at = |position: usize| Settings { gain: if position < 4800 { 1.0 } else { 0.1 } };

    let host = TestHost::new(SAMPLE_RATE, 64);
    let output = host.render_automated(&mut Gain::default(), settings_at, &input);
    let samples = &output.audio[0];

    let largest_step = samples.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
    assert!(largest_step < 0.002, "the gain jumped by {largest_step} from one sample to the next");
    assert_eq!(samples[4799], 1.0, "before the change");
    assert!((samples[9599] - 0.1).abs() < 1e-6, "after the glide: {}", samples[9599]);
}

#[test]
fn the_first_block_already_has_the_right_level() {
    // A project that was saved with the gain turned down must not start with a loud moment.
    let input = on_all_channels(&signals::constant(1.0, 64), 1);
    let output = TestHost::new(SAMPLE_RATE, 64).render(
        &mut Gain::default(),
        &Settings { gain: 0.25 },
        &input,
    );
    assert_eq!(output.audio[0][0], 0.25);
}

/// Compares against a recording of what the plugin sounded like when you last approved it
/// (`tests/golden/`). If the sound changes without you meaning to, this test tells you.
/// Meant to change it? Run `cargo xtask golden --update`.
#[test]
fn sounds_the_same_as_before() {
    let input = on_all_channels(&signals::sweep(20.0, 20_000.0, 0.5, SAMPLE_RATE, 24_000), 2);
    let settings_at = |position: usize| Settings {
        gain: if position < 12_000 { 1.0 } else { db_to_gain(-12.0) },
    };

    let host = TestHost::new(SAMPLE_RATE, 512);
    let output = host.render_automated(&mut Gain::default(), settings_at, &input);

    golden::assert_matches_golden("sweep-with-gain-change", &output.audio, SAMPLE_RATE);
}
