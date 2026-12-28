//! Tests for the sound of the plugin. Run them with `cargo test -p eq`.

use dsp_kit::{Processor, Tail, signals};
use eq::dsp::{BANDS, Band, Equalizer, Kind, Settings, response_db};
use test_kit::measure::{gain_db_at, max_difference, rms_db};
use test_kit::{Conformance, TestHost, golden, on_all_channels};

const SAMPLE_RATE: f32 = 48_000.0;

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

#[test]
fn conformance() {
    Conformance::effect(Equalizer::default)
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
fn with_every_band_at_zero_nothing_changes() {
    let input = on_all_channels(&signals::white_noise(3, 0.5, 9_600), 2);
    let output = TestHost::new(SAMPLE_RATE, 128).render(
        &mut Equalizer::default(),
        &Settings::default(),
        &input,
    );
    let difference = max_difference(&input, &output.audio).map(|difference| difference.amount);
    assert!(matches!(difference, Ok(amount) if amount < 1.0e-6), "{difference:?}");
}

#[test]
fn a_bell_changes_its_own_region_and_leaves_the_rest_alone() {
    let settings =
        with_band(2, |band| (band.frequency_hz, band.gain_db, band.q) = (1_000.0, 12.0, 2.0));
    let gain = |hz: f32| gain_db_at(&mut Equalizer::default(), &settings, hz, SAMPLE_RATE);

    assert!((gain(1_000.0) - 12.0).abs() < 0.1, "{} dB at the centre", gain(1_000.0));
    assert!(gain(100.0).abs() < 0.3, "{} dB far below", gain(100.0));
    assert!(gain(10_000.0).abs() < 0.3, "{} dB far above", gain(10_000.0));
}

#[test]
fn a_higher_q_makes_a_bell_narrower() {
    let half_an_octave_up = |q: f32| {
        let settings =
            with_band(1, |band| (band.frequency_hz, band.gain_db, band.q) = (1_000.0, 12.0, q));
        gain_db_at(&mut Equalizer::default(), &settings, 1_414.0, SAMPLE_RATE)
    };
    let (wide, narrow) = (half_an_octave_up(0.5), half_an_octave_up(5.0));
    assert!(wide > 9.0, "a wide bell still lifts {wide} dB there");
    assert!(narrow < 3.0, "a narrow bell lifts only {narrow} dB there");
}

#[test]
fn shelves_move_one_side_of_the_spectrum() {
    let low = with_band(0, |band| (band.frequency_hz, band.gain_db) = (200.0, -9.0));
    let gain = |hz: f32| gain_db_at(&mut Equalizer::default(), &low, hz, SAMPLE_RATE);
    assert!((gain(30.0) + 9.0).abs() < 0.5, "{} dB below the low shelf", gain(30.0));
    assert!(gain(5_000.0).abs() < 0.1, "{} dB above the low shelf", gain(5_000.0));

    let high = with_band(3, |band| (band.frequency_hz, band.gain_db) = (4_000.0, 6.0));
    let gain = |hz: f32| gain_db_at(&mut Equalizer::default(), &high, hz, SAMPLE_RATE);
    assert!((gain(18_000.0) - 6.0).abs() < 0.5, "{} dB above the high shelf", gain(18_000.0));
    assert!(gain(100.0).abs() < 0.1, "{} dB below the high shelf", gain(100.0));
}

#[test]
fn the_curve_the_editor_draws_is_what_the_dsp_does() {
    let settings = all_bands_at_work();
    let filters = settings.bands.map(|band| band.filter(SAMPLE_RATE));
    for hz in [40.0, 120.0, 500.0, 1_000.0, 3_000.0, 9_000.0, 16_000.0] {
        let drawn = response_db(&filters, hz, SAMPLE_RATE);
        let heard = gain_db_at(&mut Equalizer::default(), &settings, hz, SAMPLE_RATE);
        assert!((drawn - heard).abs() < 0.05, "at {hz} Hz: drawn {drawn} dB, heard {heard} dB");
    }
}

#[test]
fn the_output_knob_sets_the_level() {
    let input = on_all_channels(&signals::sine(440.0, 0.5, SAMPLE_RATE, 9_600), 1);
    let settings = Settings { output: 0.5, ..Settings::default() };
    let output =
        TestHost::new(SAMPLE_RATE, 128).render(&mut Equalizer::default(), &settings, &input);
    let change = rms_db(&output.audio[0]) - rms_db(&input[0]);
    assert!((change + 6.02).abs() < 0.05, "{change} dB");
}

#[test]
fn a_changed_band_glides_to_its_new_setting() {
    // A high tone and a high shelf: that filter reacts within a few samples, so whatever
    // takes longer is the glide.
    let input = on_all_channels(&signals::sine(8_000.0, 0.1, SAMPLE_RATE, 48_000), 1);
    let boosted = with_band(3, |band| (band.frequency_hz, band.gain_db) = (2_000.0, 18.0));
    // Half-way, the boost comes in all at once.
    let output = TestHost::new(SAMPLE_RATE, 128).render_automated(
        &mut Equalizer::default(),
        |position| if position < 24_000 { Settings::default() } else { boosted },
        &input,
    );
    // The level over five milliseconds.
    let level_db = |from: usize| rms_db(&output.audio[0][from..from + 240]);
    let (before, during, after) = (level_db(23_000), level_db(24_240), level_db(40_000));

    assert!((after - before - 18.0).abs() < 0.3, "from {before} dB to {after} dB");
    assert!(
        during > before + 1.0 && during < after - 6.0,
        "shortly after the change the level is on its way: {before}, then {during}, then {after} dB"
    );
}

#[test]
fn narrow_and_low_bands_ring_the_longest() {
    let band = |frequency_hz: f32, q: f32| Band { kind: Kind::Bell, frequency_hz, gain_db: 6.0, q };
    assert!(band(100.0, 8.0).ring_seconds() > band(100.0, 1.0).ring_seconds());
    assert!(band(100.0, 1.0).ring_seconds() > band(1_000.0, 1.0).ring_seconds());

    // The plugin reports it, so that the host does not cut the ringing off.
    let tail = |settings: &Settings| {
        let mut equalizer = Equalizer::default();
        let input = on_all_channels(&signals::impulse(512), 2);
        TestHost::new(SAMPLE_RATE, 128).render(&mut equalizer, settings, &input);
        equalizer.tail()
    };
    let narrow = tail(&with_band(1, |band| (band.frequency_hz, band.q) = (60.0, 10.0)));
    let usual = tail(&Settings::default());
    assert!(
        matches!((narrow, usual), (Tail::Samples(narrow), Tail::Samples(usual)) if narrow > 4 * usual),
        "{narrow:?} for a narrow band, {usual:?} as it comes"
    );
}

#[test]
fn the_editor_gets_the_output_and_only_while_it_is_open() {
    let input = on_all_channels(&signals::white_noise(5, 0.5, 4_800), 2);
    let host = TestHost::new(SAMPLE_RATE, 128);

    let mut equalizer = Equalizer::default();
    let (scope, sample_rate) = (equalizer.scope(), equalizer.sample_rate());
    host.render(&mut equalizer, &Settings::default(), &input);
    assert_eq!(scope.samples_written(), 4_800);
    assert_eq!(sample_rate.get(), SAMPLE_RATE);

    let mut equalizer = Equalizer::default();
    let scope = equalizer.scope();
    host.render(&mut equalizer, &Settings { watched: false, ..Settings::default() }, &input);
    assert_eq!(scope.samples_written(), 0);
}

#[test]
fn sounds_the_same_as_before() {
    assert_eq!(all_bands_at_work().bands.len(), BANDS);
    let input = on_all_channels(&signals::sweep(30.0, 16_000.0, 0.25, SAMPLE_RATE, 24_000), 2);
    let output = TestHost::new(SAMPLE_RATE, 512).render(
        &mut Equalizer::default(),
        &all_bands_at_work(),
        &input,
    );
    golden::assert_matches_golden("four-bands-on-a-sweep", &output.audio, SAMPLE_RATE);
}
