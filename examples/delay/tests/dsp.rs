//! Tests for the sound of the plugin. Run them with `cargo test -p delay`.

use delay::dsp::{Delay, LONGEST_SECONDS, Settings, Time, delay_seconds};
use dsp_kit::{NoteValue, Processor, Tail, Transport, signals};
use test_kit::measure::{index_of_peak, peak_db, rms_db};
use test_kit::{Conformance, TestHost, golden, on_all_channels};

const SAMPLE_RATE: f32 = 48_000.0;

/// Only the echoes, 100 ms apart, with nothing taken off the treble.
fn only_echoes() -> Settings {
    Settings {
        time: Time::Ms(100.0),
        feedback: 0.5,
        damping_hz: 20_000.0,
        ping_pong: false,
        mix: 1.0,
    }
}

/// A short beep followed by silence: 20 ms of a 1 kHz tone in `seconds` of signal.
fn beep(seconds: f32) -> Vec<f32> {
    let mut signal = signals::silence((seconds * SAMPLE_RATE) as usize);
    signal[..960].copy_from_slice(&signals::sine(1_000.0, 0.5, SAMPLE_RATE, 960));
    signal
}

/// The level in dB of the 20 ms that start `milliseconds` into `signal`.
fn level_at(signal: &[f32], milliseconds: usize) -> f32 {
    let start = milliseconds * 48;
    rms_db(&signal[start..start + 960])
}

#[test]
fn conformance() {
    Conformance::effect(Delay::default)
        .with_settings("default", Settings::default())
        .with_settings(
            "short, lots of feedback, ping-pong",
            Settings {
                time: Time::Ms(20.0),
                feedback: 0.9,
                damping_hz: 20_000.0,
                ping_pong: true,
                mix: 0.5,
            },
        )
        .with_settings(
            "in step with the song, dark",
            Settings {
                time: Time::Synced(NoteValue::EIGHTH.dotted()),
                feedback: 0.6,
                damping_hz: 500.0,
                ping_pong: false,
                mix: 0.2,
            },
        )
        .run();
}

#[test]
fn the_first_echo_arrives_after_the_delay_time() {
    let settings = Settings { feedback: 0.0, ..only_echoes() };
    let input = on_all_channels(&signals::impulse(9_600), 2);
    let output = TestHost::new(SAMPLE_RATE, 128).render(&mut Delay::default(), &settings, &input);
    assert_eq!(index_of_peak(&output.audio[0]), Some(4_800), "100 ms at 48 kHz");
    assert_eq!(index_of_peak(&output.audio[1]), Some(4_800));
}

#[test]
fn every_echo_is_quieter_by_the_feedback() {
    let input = on_all_channels(&beep(0.5), 1);
    let output =
        TestHost::new(SAMPLE_RATE, 256).render(&mut Delay::default(), &only_echoes(), &input);
    let echoes = &output.audio[0];

    let first = level_at(echoes, 100);
    assert!(
        (first - rms_db(&input[0][..960])).abs() < 0.2,
        "the first echo is as loud as the beep"
    );
    // A feedback of 0.5 takes 6 dB off on every round.
    for (round, milliseconds) in [200, 300, 400].into_iter().enumerate() {
        let expected = first - 6.02 * (round + 1) as f32;
        let level = level_at(echoes, milliseconds);
        assert!((level - expected).abs() < 0.3, "echo at {milliseconds} ms: {level} dB");
    }
    assert!(level_at(echoes, 150) < -80.0, "and between the echoes it is quiet");
}

#[test]
fn damping_makes_later_echoes_duller() {
    // A click holds all frequencies, so it shows what the damping takes away.
    let peaks = |damping_hz: f32| {
        let settings = Settings { damping_hz, feedback: 0.9, ..only_echoes() };
        let input = on_all_channels(&signals::impulse(24_000), 1);
        let output =
            TestHost::new(SAMPLE_RATE, 256).render(&mut Delay::default(), &settings, &input);
        (peak_db(&output.audio[0][4_700..5_000]), peak_db(&output.audio[0][19_100..19_400]))
    };
    let (bright_first, bright_fourth) = peaks(20_000.0);
    let (dark_first, dark_fourth) = peaks(1_000.0);
    assert!(dark_first < bright_first - 6.0, "even the first echo: {dark_first} dB");
    let (bright_loss, dark_loss) = (bright_first - bright_fourth, dark_first - dark_fourth);
    assert!(dark_loss > bright_loss + 6.0, "{dark_loss} dB against {bright_loss} dB");
}

#[test]
fn ping_pong_alternates_between_left_and_right() {
    let settings = Settings { ping_pong: true, ..only_echoes() };
    let input = on_all_channels(&beep(0.5), 2);
    let output = TestHost::new(SAMPLE_RATE, 256).render(&mut Delay::default(), &settings, &input);
    let (left, right) = (&output.audio[0], &output.audio[1]);

    // Echoes 1 and 3 on the left, 2 and 4 on the right.
    for (milliseconds, on_the_left) in [(100, true), (200, false), (300, true), (400, false)] {
        let (loud, quiet) = if on_the_left { (left, right) } else { (right, left) };
        assert!(level_at(loud, milliseconds) > -40.0, "echo at {milliseconds} ms is missing");
        assert!(
            level_at(quiet, milliseconds) < -80.0,
            "echo at {milliseconds} ms is on both sides"
        );
    }
}

#[test]
fn in_step_with_the_song_the_time_follows_the_tempo() {
    // A quarter note lasts half a second at 120 BPM, and two thirds of a second at 90.
    for (tempo, expected) in [(120.0, 24_000), (90.0, 32_000)] {
        let settings =
            Settings { time: Time::Synced(NoteValue::QUARTER), feedback: 0.0, ..only_echoes() };
        let host = TestHost::new(SAMPLE_RATE, 512).with_transport(Transport::playing_at(tempo));
        let input = on_all_channels(&signals::impulse(48_000), 1);
        let output = host.render(&mut Delay::default(), &settings, &input);
        assert_eq!(index_of_peak(&output.audio[0]), Some(expected), "at {tempo} BPM");
    }
}

#[test]
fn a_note_that_is_too_long_is_halved_until_it_fits() {
    assert_eq!(delay_seconds(Time::Synced(NoteValue::QUARTER), 120.0), 0.5);
    // A whole note at 60 BPM lasts four seconds: twice too long.
    assert_eq!(delay_seconds(Time::Synced(NoteValue::WHOLE), 60.0), 2.0);
    assert_eq!(delay_seconds(Time::Synced(NoteValue::WHOLE), 40.0), 1.5);
    assert!(delay_seconds(Time::Ms(5_000.0), 120.0) <= LONGEST_SECONDS);
}

#[test]
fn changing_the_time_glides_instead_of_clicking() {
    let input = on_all_channels(&signals::sine(220.0, 0.5, SAMPLE_RATE, 48_000), 1);
    let largest_step = |output: &[f32]| {
        output[12_000..].windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max)
    };
    let host = TestHost::new(SAMPLE_RATE, 128);
    let settings = Settings { feedback: 0.0, ..only_echoes() };

    let steady = host.render(&mut Delay::default(), &settings, &input);
    // The same, but half-way the time jumps from 100 ms to 30 ms.
    let changed = host.render_automated(
        &mut Delay::default(),
        |position| Settings {
            time: Time::Ms(if position < 24_000 { 100.0 } else { 30.0 }),
            ..settings
        },
        &input,
    );
    let (steady, changed) = (largest_step(&steady.audio[0]), largest_step(&changed.audio[0]));
    assert!(changed < steady * 2.0, "a step of {changed}, where a steady tone has {steady}");
}

#[test]
fn the_tail_is_as_long_as_the_echoes_last() {
    let tail_seconds = |feedback: f32| {
        let mut delay = Delay::default();
        let settings = Settings { feedback, ..only_echoes() };
        TestHost::new(SAMPLE_RATE, 64).render(&mut delay, &settings, &test_kit::silence(1, 64));
        match delay.tail() {
            Tail::Samples(samples) => samples as f32 / SAMPLE_RATE,
            other => panic!("expected a tail in samples, got {other:?}"),
        }
    };
    assert!((0.1..0.5).contains(&tail_seconds(0.0)), "one echo: {}", tail_seconds(0.0));
    assert!(tail_seconds(0.5) > 1.0, "feedback keeps it going: {}", tail_seconds(0.5));
    assert!(tail_seconds(0.9) > tail_seconds(0.5) * 4.0);
}

#[test]
fn the_editor_can_see_the_delay_time() {
    let mut delay = Delay::default();
    let seconds = delay.seconds();
    assert_eq!(seconds.get(), 0.0, "nothing to show before audio has run");
    let settings = Settings { time: Time::Synced(NoteValue::EIGHTH), ..Settings::default() };
    let host = TestHost::new(SAMPLE_RATE, 64).with_transport(Transport::playing_at(100.0));
    host.render(&mut delay, &settings, &test_kit::silence(2, 64));
    assert!((seconds.get() - 0.3).abs() < 1e-6, "an eighth at 100 BPM: {}", seconds.get());
}

#[test]
fn sounds_the_same_as_before() {
    let input = on_all_channels(&beep(1.0), 2);
    let settings = Settings { ping_pong: true, ..Settings::default() };
    let output = TestHost::new(SAMPLE_RATE, 512).render(&mut Delay::default(), &settings, &input);
    golden::assert_matches_golden("ping-pong-echoes-of-a-beep", &output.audio, SAMPLE_RATE);
}
