//! Tests for the sound of the plugin. Run them with `cargo test -p saturator`.

use dsp_kit::oversample::Oversampling;
use dsp_kit::{Processor, signals};
use saturator::dsp::{Curve, Saturator, Settings};
use test_kit::measure::{amplitude_at, index_of_peak, peak_db};
use test_kit::{Conformance, TestHost, golden, on_all_channels};

const SAMPLE_RATE: f32 = 48_000.0;

/// One second of a sine through the saturator. The first tenth is left out, where the
/// filters are still settling.
fn saturated_sine(frequency_hz: f32, amplitude: f32, settings: &Settings) -> Vec<f32> {
    let input = on_all_channels(&signals::sine(frequency_hz, amplitude, SAMPLE_RATE, 48_000), 1);
    let output =
        TestHost::new(SAMPLE_RATE, 256).render(&mut Saturator::default(), settings, &input);
    output.audio[0][4_800..].to_vec()
}

fn decibels(amplitude: f32) -> f32 {
    20.0 * amplitude.max(1.0e-12).log10()
}

#[test]
fn conformance() {
    Conformance::effect(Saturator::default)
        .with_settings("default", Settings::default())
        .with_settings(
            "folding hard at 4x",
            Settings {
                drive: 30.0,
                curve: Curve::Fold,
                oversampling: Oversampling::X4,
                output: 0.5,
                mix: 1.0,
            },
        )
        .with_settings(
            "hard clipping without oversampling",
            Settings {
                drive: 60.0,
                curve: Curve::Hard,
                oversampling: Oversampling::Off,
                output: 1.0,
                mix: 1.0,
            },
        )
        .with_settings(
            "half tube, half dry",
            Settings { curve: Curve::Tube, mix: 0.5, ..Settings::default() },
        )
        .run();
}

#[test]
fn a_quiet_signal_is_left_almost_alone() {
    // Far down in the middle of the curve, where it is nearly straight.
    let settings = Settings { drive: 1.0, ..Settings::default() };
    let output = saturated_sine(1_000.0, 0.01, &settings);
    let change = decibels(amplitude_at(&output, 1_000.0, SAMPLE_RATE) / 0.01);
    assert!(change.abs() < 0.05, "changed by {change} dB");
    assert!(decibels(amplitude_at(&output, 3_000.0, SAMPLE_RATE)) < -120.0, "no harmonics");
}

#[test]
fn more_drive_adds_more_harmonics() {
    // The third harmonic of a 1 kHz tone, at three amounts of drive.
    let third_harmonic = |drive: f32| {
        let output = saturated_sine(1_000.0, 0.25, &Settings { drive, ..Settings::default() });
        decibels(amplitude_at(&output, 3_000.0, SAMPLE_RATE))
    };
    let (little, some, much) = (third_harmonic(1.0), third_harmonic(4.0), third_harmonic(16.0));
    assert!(little < -45.0, "{little} dB");
    assert!(some > little + 15.0, "{some} dB");
    assert!(much > some + 6.0, "{much} dB");
}

#[test]
fn however_hard_it_is_driven_the_level_stays_around_full_scale() {
    for curve in [Curve::Soft, Curve::Tube, Curve::Hard, Curve::Fold] {
        for oversampling in [Oversampling::Off, Oversampling::X4] {
            let settings = Settings { drive: 100.0, curve, oversampling, ..Settings::default() };
            let peak = peak_db(&saturated_sine(220.0, 1.0, &settings));
            // The curves themselves never exceed full scale. The filters after them (the DC
            // blocker, the oversampler) can add a little on top of a flattened wave.
            assert!(peak < 2.5, "{curve:?}, {oversampling:?}: {peak} dB");
        }
    }
}

#[test]
fn the_tube_curve_adds_even_harmonics_and_leaves_no_offset() {
    let second_harmonic = |curve: Curve| {
        let output = saturated_sine(1_000.0, 0.5, &Settings { curve, ..Settings::default() });
        decibels(amplitude_at(&output, 2_000.0, SAMPLE_RATE))
    };
    assert!(second_harmonic(Curve::Soft) < -100.0, "a symmetric curve has none");
    assert!(second_harmonic(Curve::Tube) > -30.0, "{} dB", second_harmonic(Curve::Tube));

    // A lopsided curve pushes the wave off-centre. The DC blocker brings it back.
    let output =
        saturated_sine(1_000.0, 0.5, &Settings { curve: Curve::Tube, ..Settings::default() });
    let offset = output.iter().sum::<f32>() / output.len() as f32;
    assert!(offset.abs() < 1.0e-3, "an offset of {offset}");
}

#[test]
fn oversampling_keeps_false_tones_away() {
    // A 7 kHz tone, saturated. Its fifth harmonic is at 35 kHz: too high for a sample rate
    // of 48 kHz, where it comes back as a false tone at 13 kHz.
    let false_tone = |oversampling: Oversampling| {
        let output =
            saturated_sine(7_000.0, 1.0, &Settings { oversampling, ..Settings::default() });
        decibels(amplitude_at(&output, 13_000.0, SAMPLE_RATE))
    };
    let (off, twice, four_times) =
        (false_tone(Oversampling::Off), false_tone(Oversampling::X2), false_tone(Oversampling::X4));
    assert!(off > -25.0, "without oversampling it is plainly there: {off} dB");
    assert!(twice < -90.0, "2x: {twice} dB");
    assert!(four_times < -90.0, "4x: {four_times} dB");
}

#[test]
fn the_latency_is_the_same_at_every_setting_and_the_dry_signal_waits_for_it() {
    for oversampling in [Oversampling::Off, Oversampling::X2, Oversampling::X4] {
        let mut saturator = Saturator::default();
        // Half dry, half wet: if the two were not lined up, one click would become two.
        let settings = Settings { oversampling, drive: 1.0, mix: 0.5, ..Settings::default() };
        let mut click = signals::silence(4_800);
        click[1_000] = 0.5;
        let input = on_all_channels(&click, 1);
        let output = TestHost::new(SAMPLE_RATE, 64).render(&mut saturator, &settings, &input);

        assert_eq!(saturator.latency_samples(), 39, "{oversampling:?}");
        let output = &output.audio[0];
        assert_eq!(index_of_peak(output), Some(1_039), "{oversampling:?}");
        assert!(output[1_000].abs() < 0.01, "{oversampling:?}: the dry click came early");
    }
}

#[test]
fn the_output_knob_sets_the_level_after_the_curve() {
    let loud = saturated_sine(220.0, 1.0, &Settings { drive: 100.0, ..Settings::default() });
    let quiet =
        saturated_sine(220.0, 1.0, &Settings { drive: 100.0, output: 0.25, ..Settings::default() });
    assert!((peak_db(&loud) - peak_db(&quiet) - 12.04).abs() < 0.1);
}

#[test]
fn the_editor_can_see_the_input_level() {
    let mut saturator = Saturator::default();
    let level = saturator.input_level();
    let input = on_all_channels(&signals::sine(440.0, 0.3, SAMPLE_RATE, 4_800), 2);
    TestHost::new(SAMPLE_RATE, 128).render(&mut saturator, &Settings::default(), &input);
    assert!((level.take() - 0.3).abs() < 0.001);
}

#[test]
fn sounds_the_same_as_before() {
    let input = on_all_channels(&signals::sweep(40.0, 8_000.0, 0.7, SAMPLE_RATE, 24_000), 2);
    let settings =
        Settings { curve: Curve::Tube, oversampling: Oversampling::X4, ..Settings::default() };
    let output =
        TestHost::new(SAMPLE_RATE, 512).render(&mut Saturator::default(), &settings, &input);
    golden::assert_matches_golden("tube-on-a-sweep", &output.audio, SAMPLE_RATE);
}
