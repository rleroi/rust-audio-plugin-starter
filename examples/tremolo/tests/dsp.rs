//! Tests for the sound of the plugin. Run them with `cargo test -p tremolo`.

use dsp_kit::lfo::Shape;
use dsp_kit::{NoteValue, Transport, signals};
use test_kit::{Conformance, TestHost, golden, on_all_channels};
use tremolo::dsp::{Rate, Settings, Tremolo, gain_at};

const SAMPLE_RATE: f32 = 48_000.0;

#[test]
fn conformance() {
    Conformance::effect(Tremolo::default)
        .with_settings("default", Settings::default())
        .with_settings(
            "fast square, full depth",
            Settings { rate: Rate::Hz(20.0), depth: 1.0, shape: Shape::Square },
        )
        .with_settings(
            "synced triangle",
            Settings {
                rate: Rate::Synced(NoteValue::SIXTEENTH),
                depth: 0.8,
                shape: Shape::Triangle,
            },
        )
        .with_settings("no depth", Settings { depth: 0.0, ..Settings::default() })
        .run();
}

/// A constant input makes the volume curve itself visible in the output.
fn volume_curve(settings: &Settings, host: TestHost, seconds: f32) -> Vec<f32> {
    let frames = (seconds * SAMPLE_RATE) as usize;
    let input = on_all_channels(&signals::constant(1.0, frames), 1);
    host.render(&mut Tremolo::default(), settings, &input).audio.remove(0)
}

#[test]
fn the_volume_moves_between_full_and_the_depth() {
    let settings = Settings { rate: Rate::Hz(4.0), depth: 0.6, shape: Shape::Sine };
    let curve = volume_curve(&settings, TestHost::new(SAMPLE_RATE, 256), 1.0);

    let loudest = curve.iter().copied().fold(0.0, f32::max);
    let quietest = curve.iter().copied().fold(1.0, f32::min);
    assert!((loudest - 1.0).abs() < 0.01, "loudest {loudest}");
    assert!((quietest - 0.4).abs() < 0.01, "quietest {quietest}");
}

#[test]
fn no_depth_changes_nothing() {
    let settings = Settings { depth: 0.0, ..Settings::default() };
    let curve = volume_curve(&settings, TestHost::new(SAMPLE_RATE, 64), 0.5);
    assert!(curve.iter().all(|gain| (gain - 1.0).abs() < 1e-6));
}

#[test]
fn four_hertz_means_four_dips_per_second() {
    let settings = Settings { rate: Rate::Hz(4.0), depth: 1.0, shape: Shape::Sine };
    let curve = volume_curve(&settings, TestHost::new(SAMPLE_RATE, 512), 1.0);
    assert_eq!(count_dips(&curve), 4);
}

#[test]
fn synced_to_the_song_it_follows_the_tempo() {
    // Eighth notes at 120 BPM: four per second. At 60 BPM: two per second.
    let settings =
        Settings { rate: Rate::Synced(NoteValue::EIGHTH), depth: 1.0, shape: Shape::Sine };
    for (tempo, expected_dips) in [(120.0, 4), (60.0, 2)] {
        let host = TestHost::new(SAMPLE_RATE, 512).with_transport(Transport::playing_at(tempo));
        assert_eq!(
            count_dips(&volume_curve(&settings, host, 1.0)),
            expected_dips,
            "at {tempo} BPM"
        );
    }
}

#[test]
fn synced_it_lines_up_with_the_song_wherever_playback_starts() {
    let settings =
        Settings { rate: Rate::Synced(NoteValue::QUARTER), depth: 1.0, shape: Shape::SawUp };
    // Playback starts half a beat into the song: the LFO must be half-way through its round.
    let mut transport = Transport::playing_at(120.0);
    transport.position_beats = Some(8.5);
    let host = TestHost::new(SAMPLE_RATE, 64).with_transport(transport);
    let curve = volume_curve(&settings, host, 0.1);
    // A rising saw at half-way is at its middle: the volume is half-way too.
    let expected = gain_at(0.0, 1.0);
    assert!((curve[200] - expected).abs() < 0.03, "{} instead of {expected}", curve[200]);
}

#[test]
fn a_square_wave_switches_without_clicking() {
    let settings = Settings { rate: Rate::Hz(8.0), depth: 1.0, shape: Shape::Square };
    let curve = volume_curve(&settings, TestHost::new(SAMPLE_RATE, 128), 1.0);
    let largest_step = curve.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0, f32::max);
    assert!(largest_step < 0.05, "the volume jumped by {largest_step} in one sample");
    // ...and it is still a square: it spends most of its time at the two extremes.
    let at_extremes = curve.iter().filter(|gain| **gain > 0.98 || **gain < 0.02).count();
    assert!(at_extremes > curve.len() * 8 / 10, "only {at_extremes} of {} samples", curve.len());
}

#[test]
fn the_editor_can_see_where_the_lfo_is() {
    let mut tremolo = Tremolo::default();
    let phase = tremolo.phase();
    let settings = Settings { rate: Rate::Hz(1.0), ..Settings::default() };
    // A quarter of a second at one round per second.
    let input = on_all_channels(&signals::constant(1.0, 12_000), 2);
    TestHost::new(SAMPLE_RATE, 480).render(&mut tremolo, &settings, &input);
    assert!((phase.get() - 0.25).abs() < 0.001, "phase {}", phase.get());
}

#[test]
fn sounds_the_same_as_before() {
    let input = on_all_channels(&signals::sine(220.0, 0.5, SAMPLE_RATE, 24_000), 2);
    let settings = Settings { rate: Rate::Hz(6.0), depth: 0.8, shape: Shape::Triangle };
    let output = TestHost::new(SAMPLE_RATE, 512).render(&mut Tremolo::default(), &settings, &input);
    golden::assert_matches_golden("triangle-on-a-sine", &output.audio, SAMPLE_RATE);
}

/// How often the curve goes from above the middle to below it.
fn count_dips(curve: &[f32]) -> usize {
    curve.windows(2).filter(|pair| pair[0] >= 0.5 && pair[1] < 0.5).count()
}
