//! Tests for the sound of the plugin. Run them with `cargo test -p linear-eq`.

use dsp_kit::{Processor, signals};
use linear_eq::dsp::{Band, LinearEqualizer, Settings, response_db};
use test_kit::measure::{amplitude_at, gain_db_at, index_of_peak, max_difference, peak};
use test_kit::{Conformance, TestHost, golden, on_all_channels};

const SAMPLE_RATE: f32 = 48_000.0;
/// What the plugin reports at 48 kHz.
const LATENCY: usize = 3072;

/// The default settings with one band changed.
fn with_band(index: usize, change: impl FnOnce(&mut Band)) -> Settings {
    let mut settings = Settings::default();
    change(&mut settings.bands[index]);
    settings
}

/// Settings in which every band does something.
fn all_bands_at_work() -> Settings {
    let mut settings = Settings::default();
    let changes =
        [(120.0, 9.0, 0.7), (500.0, -12.0, 4.0), (3_000.0, 6.0, 0.7), (6_000.0, 9.0, 0.7)];
    for (band, (frequency_hz, gain_db, q)) in settings.bands.iter_mut().zip(changes) {
        (band.frequency_hz, band.gain_db, band.q) = (frequency_hz, gain_db, q);
    }
    settings
}

/// Among the usual checks, this one is the point of the example: the latency the plugin
/// reports is measured against the latency it has.
#[test]
fn conformance() {
    Conformance::effect(LinearEqualizer::default)
        .with_settings("flat", Settings::default())
        .with_settings("all bands at work", all_bands_at_work())
        .with_settings(
            "a narrow boost far down",
            with_band(1, |band| (band.frequency_hz, band.gain_db, band.q) = (60.0, 18.0, 10.0)),
        )
        .with_settings(
            "editor closed, turned down",
            Settings { watched: false, output: 0.25, ..all_bands_at_work() },
        )
        .run();
}

#[test]
fn the_latency_is_reported_and_does_not_depend_on_the_bands() {
    let latency = |settings: &Settings| {
        let mut equalizer = LinearEqualizer::default();
        let input = on_all_channels(&signals::impulse(512), 2);
        TestHost::new(SAMPLE_RATE, 128).render(&mut equalizer, settings, &input);
        equalizer.latency_samples() as usize
    };
    assert_eq!(latency(&Settings::default()), LATENCY);
    assert_eq!(latency(&all_bands_at_work()), LATENCY);
}

#[test]
fn with_every_band_at_zero_the_sound_is_only_late() {
    let input = on_all_channels(&signals::white_noise(3, 0.5, 12_000), 2);
    let output = TestHost::new(SAMPLE_RATE, 128).render(
        &mut LinearEqualizer::default(),
        &Settings::default(),
        &input,
    );
    let late_input: Vec<Vec<f32>> =
        input.iter().map(|channel| channel[..12_000 - LATENCY].to_vec()).collect();
    let on_time: Vec<Vec<f32>> =
        output.audio.iter().map(|channel| channel[LATENCY..].to_vec()).collect();
    let difference = max_difference(&late_input, &on_time).map(|difference| difference.amount);
    assert!(matches!(difference, Ok(amount) if amount < 1.0e-4), "{difference:?}");
}

#[test]
fn a_bell_changes_its_own_region_and_leaves_the_rest_alone() {
    let settings =
        with_band(2, |band| (band.frequency_hz, band.gain_db, band.q) = (1_000.0, 12.0, 2.0));
    let gain = |hz: f32| gain_db_at(&mut LinearEqualizer::default(), &settings, hz, SAMPLE_RATE);

    assert!((gain(1_000.0) - 12.0).abs() < 0.2, "{} dB at the centre", gain(1_000.0));
    assert!(gain(100.0).abs() < 0.3, "{} dB far below", gain(100.0));
    assert!(gain(10_000.0).abs() < 0.3, "{} dB far above", gain(10_000.0));
}

#[test]
fn the_curve_the_editor_draws_is_what_the_dsp_does() {
    let settings = all_bands_at_work();
    let filters = settings.bands.map(|band| band.filter(SAMPLE_RATE));
    // From the low mids up. Further down the filter follows the curve only roughly: see
    // `LinearPhaseFilter`.
    for hz in [250.0, 500.0, 1_000.0, 3_000.0, 9_000.0, 16_000.0] {
        let drawn = response_db(&filters, hz, SAMPLE_RATE);
        let heard = gain_db_at(&mut LinearEqualizer::default(), &settings, hz, SAMPLE_RATE);
        assert!((drawn - heard).abs() < 0.5, "at {hz} Hz: drawn {drawn} dB, heard {heard} dB");
    }
}

/// What "linear phase" means, in a picture: a click that goes in comes out as a shape that
/// looks the same forwards and backwards. An ordinary filter only rings after the click.
#[test]
fn a_click_rings_equally_before_and_after() {
    let settings =
        with_band(1, |band| (band.frequency_hz, band.gain_db, band.q) = (800.0, 18.0, 8.0));
    let input = on_all_channels(&signals::impulse(8_000), 1);
    let output =
        TestHost::new(SAMPLE_RATE, 128).render(&mut LinearEqualizer::default(), &settings, &input);
    let samples = &output.audio[0];

    assert_eq!(index_of_peak(samples), Some(LATENCY), "the click itself is late by the latency");
    for offset in 1..1_500 {
        let (before, after) = (samples[LATENCY - offset], samples[LATENCY + offset]);
        assert!((before - after).abs() < 1.0e-4, "{offset} samples away: {before} and {after}");
    }
    assert!(peak(&samples[LATENCY - 600..LATENCY - 100]) > 0.001, "it does ring before the click");
}

/// What it is good for: mixed with the original (which the host delays to match), every
/// frequency simply adds up. With an ordinary equalizer, frequencies on the slope of a band
/// are shifted against the original, and the sum comes out quieter than it should.
#[test]
fn mixed_with_the_original_nothing_cancels() {
    let settings =
        with_band(2, |band| (band.frequency_hz, band.gain_db, band.q) = (1_000.0, 12.0, 4.0));
    // On the slope of the bell, where an ordinary filter shifts the most.
    let hz = 850.0;
    let input = on_all_channels(&signals::sine(hz, 0.25, SAMPLE_RATE, 24_000), 1);
    let output =
        TestHost::new(SAMPLE_RATE, 256).render(&mut LinearEqualizer::default(), &settings, &input);

    let wet = &output.audio[0][12_000..];
    let dry = &input[0][12_000 - LATENCY..24_000 - LATENCY];
    let mixed: Vec<f32> = wet.iter().zip(dry).map(|(wet, dry)| wet + dry).collect();

    let (wet, dry, mixed) = (
        amplitude_at(wet, hz, SAMPLE_RATE),
        amplitude_at(dry, hz, SAMPLE_RATE),
        amplitude_at(&mixed, hz, SAMPLE_RATE),
    );
    assert!(wet > 1.5 * dry, "the bell lifts this frequency: {dry} becomes {wet}");
    assert!((mixed - (wet + dry)).abs() < 0.002, "{wet} + {dry} gives {mixed}");
}

#[test]
fn a_changed_band_comes_in_without_a_click() {
    // A low, steady tone makes any jump in the output stand out.
    let input = on_all_channels(&signals::sine(100.0, 0.5, SAMPLE_RATE, 24_000), 1);
    let boosted = with_band(0, |band| (band.frequency_hz, band.gain_db) = (400.0, 12.0));
    let output = TestHost::new(SAMPLE_RATE, 128).render_automated(
        &mut LinearEqualizer::default(),
        |position| if position < 12_000 { Settings::default() } else { boosted },
        &input,
    );
    let samples = &output.audio[0][6_000..];
    let largest_step = samples.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
    // The tone itself, four times as loud at the end, moves by 0.026 per sample at most.
    assert!(largest_step < 0.03, "the output jumped by {largest_step}");
    assert!(peak(&samples[14_000..]) > 1.8, "the boost has arrived");
}

#[test]
fn the_editor_gets_the_output_and_only_while_it_is_open() {
    let input = on_all_channels(&signals::white_noise(5, 0.5, 4_800), 2);
    let host = TestHost::new(SAMPLE_RATE, 128);

    let mut equalizer = LinearEqualizer::default();
    let (scope, sample_rate) = (equalizer.scope(), equalizer.sample_rate());
    host.render(&mut equalizer, &Settings::default(), &input);
    assert_eq!(scope.samples_written(), 4_800);
    assert_eq!(sample_rate.get(), SAMPLE_RATE);

    let mut equalizer = LinearEqualizer::default();
    let scope = equalizer.scope();
    host.render(&mut equalizer, &Settings { watched: false, ..Settings::default() }, &input);
    assert_eq!(scope.samples_written(), 0);
}

#[test]
fn sounds_the_same_as_before() {
    let input = on_all_channels(&signals::sweep(30.0, 16_000.0, 0.25, SAMPLE_RATE, 24_000), 2);
    let output = TestHost::new(SAMPLE_RATE, 512).render(
        &mut LinearEqualizer::default(),
        &all_bands_at_work(),
        &input,
    );
    golden::assert_matches_golden("four-bands-on-a-sweep", &output.audio, SAMPLE_RATE);
}
