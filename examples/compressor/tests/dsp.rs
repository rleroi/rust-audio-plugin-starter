//! Tests for the sound of the plugin. Run them with `cargo test -p compressor`.

use compressor::dsp::{Compressor, Settings};
use dsp_kit::dynamics::GainComputer;
use dsp_kit::math::{db_to_gain, gain_to_db};
use dsp_kit::{Processor, signals};
use test_kit::measure::{index_of_peak, peak};
use test_kit::{Conformance, TestHost, golden, on_all_channels};

const SAMPLE_RATE: f32 = 48_000.0;
/// The lookahead time of 5 ms in samples: by this much the output is late.
const LATENCY: usize = 240;

/// A steady level: quiet, then loud for half a second, then quiet again.
fn loud_in_the_middle(quiet: f32, loud: f32) -> Vec<f32> {
    let mut signal = signals::constant(quiet, 72_000);
    signal[24_000..48_000].fill(loud);
    signal
}

/// The mono `input` through the compressor.
fn compressed(settings: &Settings, input: &[f32]) -> Vec<f32> {
    let host = TestHost::new(SAMPLE_RATE, 128);
    let output = host.render(&mut Compressor::default(), settings, &on_all_channels(input, 1));
    output.audio[0].clone()
}

/// By how many dB the sample that went in at `position` was turned down.
fn reduction_db(input: &[f32], output: &[f32], position: usize) -> f32 {
    -gain_to_db(output[position + LATENCY] / input[position])
}

#[test]
fn conformance() {
    Conformance::effect(Compressor::default)
        .with_settings("default", Settings::default())
        .with_settings(
            "listening to the sidechain",
            Settings { sidechain: true, ..Settings::default() },
        )
        .with_settings("looking ahead", Settings { lookahead: true, ..Settings::default() })
        .with_settings(
            "a fast limiter with makeup gain",
            Settings {
                curve: GainComputer { threshold_db: -30.0, ratio: 20.0, knee_db: 0.0 },
                attack_ms: 0.1,
                release_ms: 50.0,
                makeup: 2.0,
                ..Settings::default()
            },
        )
        .run();
}

#[test]
fn a_quiet_sound_passes_untouched() {
    // Peaks at -26 dB, well under the threshold of -18 dB.
    let input = signals::white_noise(11, 0.05, 9_600);
    let output = compressed(&Settings::default(), &input);
    assert_eq!(output[LATENCY..], input[..9_600 - LATENCY], "the same sound, a little later");
}

#[test]
fn a_loud_sound_comes_out_as_far_over_the_threshold_as_the_ratio_says() {
    let settings = Settings::default(); // threshold -18 dB, ratio 4:1
    let input = signals::constant(0.5, 48_000);
    let output = compressed(&settings, &input);

    // About 12 dB over the threshold going in, a quarter of that coming out.
    let over_db = gain_to_db(0.5) + 18.0;
    let expected_db = -18.0 + over_db / 4.0;
    let settled_db = gain_to_db(output[47_000]);
    assert!((settled_db - expected_db).abs() < 0.01, "{settled_db} dB, expected {expected_db} dB");
}

#[test]
fn attack_and_release_set_how_fast_it_reacts() {
    let settings = Settings { attack_ms: 10.0, release_ms: 120.0, ..Settings::default() };
    let input = loud_in_the_middle(0.01, 0.5);
    let output = compressed(&settings, &input);
    let reduction_db = |position: usize| reduction_db(&input, &output, position);
    let full = reduction_db(47_000);
    assert!((full - 8.98).abs() < 0.05, "{full} dB when settled");

    // One attack time after the sound got loud, about two thirds of the way there.
    let after_attack = reduction_db(24_000 + 480);
    assert!((after_attack / full - 0.63).abs() < 0.03, "{after_attack} dB of {full} dB");
    // One release time after it got quiet again, about two thirds of the way back.
    let after_release = reduction_db(48_000 + 5_760);
    assert!((after_release / full - 0.37).abs() < 0.03, "{after_release} dB of {full} dB");
    assert!(reduction_db(71_000) < 0.2, "let go completely in the end");
}

#[test]
fn with_the_sidechain_on_it_listens_to_the_other_input() {
    // A quiet steady sound, and a sidechain that gets loud in the middle.
    let input = on_all_channels(&signals::constant(0.05, 72_000), 2);
    let sidechain = on_all_channels(&loud_in_the_middle(0.0, 0.8), 2);
    let host = TestHost::new(SAMPLE_RATE, 128).with_sidechain(sidechain);

    let settings = Settings { sidechain: true, ..Settings::default() };
    let ducked = host.render(&mut Compressor::default(), &settings, &input).audio;
    assert_eq!(ducked[0][20_000], 0.05, "untouched while the sidechain is quiet");
    assert!(ducked[0][47_000] < 0.014, "turned down while it is loud: {}", ducked[0][47_000]);
    assert!(
        ducked[0][71_000] > 0.048,
        "and all but back half a second later: {}",
        ducked[0][71_000]
    );
    assert_eq!(ducked[0], ducked[1], "left and right are turned down together");

    // Switched off, the sidechain can be as loud as it likes.
    let settings = Settings { sidechain: false, ..Settings::default() };
    let alone = host.render(&mut Compressor::default(), &settings, &input).audio;
    assert!(alone[0][LATENCY..].iter().all(|sample| *sample == 0.05));
}

#[test]
fn without_a_sidechain_input_it_listens_to_the_sound_itself() {
    // Hosts without sidechain support give the plugin no such input at all.
    let settings = Settings { sidechain: true, ..Settings::default() };
    let input = signals::constant(0.5, 48_000);
    assert_eq!(compressed(&settings, &input), compressed(&Settings::default(), &input));
}

#[test]
fn looking_ahead_catches_the_start_of_a_loud_sound() {
    let curve = GainComputer { threshold_db: -20.0, ratio: 20.0, knee_db: 0.0 };
    let settings = Settings { curve, attack_ms: 2.0, ..Settings::default() };
    let input = loud_in_the_middle(0.0, 0.9);

    // Without, the compressor only starts when the sound is already there: the first
    // moment gets through at full level.
    let late = compressed(&settings, &input);
    assert!(peak(&late) > 0.85, "{}", peak(&late));
    // With, it has turned down most of the way by the time the sound arrives.
    let in_time = compressed(&Settings { lookahead: true, ..settings }, &input);
    assert!(peak(&in_time) < 0.3, "{}", peak(&in_time));
}

#[test]
fn the_output_is_as_late_with_lookahead_as_without() {
    for lookahead in [false, true] {
        let mut compressor = Compressor::default();
        let mut click = signals::silence(4_800);
        click[1_000] = 0.01;
        let settings = Settings { lookahead, ..Settings::default() };
        let host = TestHost::new(SAMPLE_RATE, 64);
        let output = host.render(&mut compressor, &settings, &on_all_channels(&click, 1));

        assert_eq!(compressor.latency_samples() as usize, LATENCY, "lookahead {lookahead}");
        assert_eq!(index_of_peak(&output.audio[0]), Some(1_000 + LATENCY), "lookahead {lookahead}");
    }
}

#[test]
fn makeup_gain_lifts_what_comes_out() {
    let input = signals::white_noise(11, 0.05, 9_600);
    let output = compressed(&Settings { makeup: db_to_gain(6.0), ..Settings::default() }, &input);
    let lift_db = gain_to_db(peak(&output) / peak(&input[..9_600 - LATENCY]));
    assert!((lift_db - 6.0).abs() < 0.01, "{lift_db} dB");
}

#[test]
fn the_editor_can_see_the_level_and_the_reduction() {
    let mut compressor = Compressor::default();
    let (level, reduction) = (compressor.level(), compressor.reduction());
    let input = on_all_channels(&signals::constant(0.5, 48_000), 2);
    TestHost::new(SAMPLE_RATE, 128).render(&mut compressor, &Settings::default(), &input);

    assert_eq!(level.take(), 0.5);
    assert!((reduction.take() - 8.98).abs() < 0.05);
    assert_eq!(reduction.take(), 0.0, "taking starts the measurement over");
}

#[test]
fn sounds_the_same_as_before() {
    // One bar of drums, with the peaks taken down hard.
    let mut drums = signals::DrumLoop::new();
    drums.prepare(SAMPLE_RATE, 120.0);
    let beat: Vec<f32> = (0..96_000).map(|_| drums.next_sample()).collect();
    let settings = Settings {
        curve: GainComputer { threshold_db: -24.0, ratio: 6.0, knee_db: 6.0 },
        attack_ms: 5.0,
        release_ms: 80.0,
        makeup: 2.0,
        lookahead: true,
        ..Settings::default()
    };
    let output = TestHost::new(SAMPLE_RATE, 512).render(
        &mut Compressor::default(),
        &settings,
        &on_all_channels(&beat, 2),
    );
    golden::assert_matches_golden("drums-with-the-peaks-down", &output.audio, SAMPLE_RATE);
}
