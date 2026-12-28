//! Tests for the sound of the plugin. Run them with `cargo test -p sampler`.

use dsp_kit::sample::SampleBuffer;
use dsp_kit::{Event, EventKind, Note, signals};
use sampler::dsp::{Sampler, Settings, built_in_sample};
use std::sync::Arc;
use test_kit::measure::{amplitude_at, peak, rms_db};
use test_kit::{Conformance, TestHost, golden, silence};

const SAMPLE_RATE: f32 = 48_000.0;

/// Settings without fades, for exact measurements.
fn plain() -> Settings {
    Settings { attack_ms: 0.0, release_ms: 1.0, volume: 1.0, ..Settings::default() }
}

/// A sampler that plays `sample` instead of its built-in sound.
fn sampler_with(sample: SampleBuffer) -> Sampler {
    let sampler = Sampler::default();
    sampler.loader().send(Arc::new(sample));
    sampler
}

/// Two seconds of a 440 Hz sine, recorded at `sample_rate`.
fn sine(sample_rate: f32) -> SampleBuffer {
    SampleBuffer::mono(
        signals::sine(440.0, 0.5, sample_rate, 2 * sample_rate as usize),
        sample_rate,
    )
}

fn play(
    mut sampler: Sampler,
    settings: &Settings,
    events: Vec<Event>,
    seconds: f32,
) -> Vec<Vec<f32>> {
    let host = TestHost::new(SAMPLE_RATE, 128).with_events(events);
    host.render(&mut sampler, settings, &silence(2, (seconds * SAMPLE_RATE) as usize)).audio
}

fn at(seconds: f32) -> u32 {
    (seconds * SAMPLE_RATE) as u32
}

#[test]
fn conformance() {
    Conformance::instrument(Sampler::default)
        .with_settings("default", Settings::default())
        .with_settings(
            "slow fades, far from the root key",
            Settings {
                root_key: 100,
                tune_semitones: -12.0,
                attack_ms: 500.0,
                release_ms: 2_000.0,
                volume: 2.0,
            },
        )
        .with_settings(
            "no fades at all",
            Settings {
                root_key: 20,
                tune_semitones: 12.0,
                attack_ms: 0.0,
                release_ms: 0.0,
                volume: 0.1,
            },
        )
        .run();
}

#[test]
fn the_root_key_plays_the_recording_as_it_is() {
    let recording = sine(SAMPLE_RATE);
    let expected = recording.channel(0)[..4_800].to_vec();
    let audio = play(sampler_with(recording), &plain(), vec![Event::note_on(0, 60, 1.0)], 0.1);
    let worst = audio[0]
        .iter()
        .zip(&expected)
        .map(|(played, recorded)| (played - recorded).abs())
        .fold(0.0, f32::max);
    assert!(worst < 1.0e-6, "off by {worst}");
    assert_eq!(audio[0], audio[1], "a mono recording comes out of both sides");
}

#[test]
fn other_keys_change_the_pitch() {
    let events = |key| vec![Event::note_on(0, key, 1.0)];
    let octave_up = play(sampler_with(sine(SAMPLE_RATE)), &plain(), events(72), 0.5);
    assert!(amplitude_at(&octave_up[0], 880.0, SAMPLE_RATE) > 0.45);
    let fifth_down = play(sampler_with(sine(SAMPLE_RATE)), &plain(), events(53), 0.5);
    assert!(amplitude_at(&fifth_down[0], 293.66, SAMPLE_RATE) > 0.45);
}

#[test]
fn root_key_and_tuning_move_the_pitch() {
    let events = vec![Event::note_on(0, 60, 1.0)];
    let settings = Settings { root_key: 48, tune_semitones: 7.0, ..plain() };
    // An octave above the root key, and a fifth on top: 440 Hz times 2 times 1.4983.
    let audio = play(sampler_with(sine(SAMPLE_RATE)), &settings, events, 0.5);
    assert!(amplitude_at(&audio[0], 1_318.5, SAMPLE_RATE) > 0.4);
}

#[test]
fn a_recording_made_at_another_sample_rate_keeps_its_pitch() {
    let audio = play(sampler_with(sine(44_100.0)), &plain(), vec![Event::note_on(0, 60, 1.0)], 0.5);
    assert!(amplitude_at(&audio[0], 440.0, SAMPLE_RATE) > 0.45);
}

#[test]
fn a_stereo_recording_keeps_its_sides() {
    let left = signals::sine(440.0, 0.5, SAMPLE_RATE, 48_000);
    let right = signals::sine(660.0, 0.5, SAMPLE_RATE, 48_000);
    let recording = SampleBuffer::new(vec![left, right], SAMPLE_RATE);
    let audio = play(sampler_with(recording), &plain(), vec![Event::note_on(0, 60, 1.0)], 0.5);
    assert!(amplitude_at(&audio[0], 440.0, SAMPLE_RATE) > 0.45);
    assert!(amplitude_at(&audio[1], 660.0, SAMPLE_RATE) > 0.45);
    assert!(amplitude_at(&audio[1], 440.0, SAMPLE_RATE) < 0.001);
}

#[test]
fn a_note_ends_with_its_key_or_with_the_recording() {
    let short = SampleBuffer::mono(signals::sine(440.0, 0.5, SAMPLE_RATE, 4_800), SAMPLE_RATE);
    let audio = play(sampler_with(short), &plain(), vec![Event::note_on(0, 60, 1.0)], 0.3);
    assert!(peak(&audio[0][..4_800]) > 0.4);
    assert_eq!(peak(&audio[0][4_800..]), 0.0, "the recording is over");

    let events = vec![Event::note_on(0, 60, 1.0), Event::note_off(at(0.1), 60)];
    let settings = Settings { release_ms: 50.0, ..plain() };
    let audio = play(sampler_with(sine(SAMPLE_RATE)), &settings, events, 0.4);
    assert!(peak(&audio[0][at(0.1) as usize..at(0.11) as usize]) > 0.05, "fades, no hard cut");
    assert!(peak(&audio[0][at(0.2) as usize..]) < 1.0e-4, "silent after the fade");
}

#[test]
fn the_attack_fades_the_note_in() {
    let settings = Settings { attack_ms: 100.0, ..plain() };
    let audio =
        play(sampler_with(sine(SAMPLE_RATE)), &settings, vec![Event::note_on(0, 60, 1.0)], 0.3);
    let early = rms_db(&audio[0][..at(0.02) as usize]);
    let late = rms_db(&audio[0][at(0.15) as usize..]);
    assert!(late - early > 15.0, "{early} dB at first, {late} dB later");
}

#[test]
fn the_pitch_wheel_bends_two_semitones() {
    let events = vec![
        Event::new(0, EventKind::PitchBend { channel: 0, value: 1.0 }),
        Event::note_on(0, 60, 1.0),
    ];
    let audio = play(sampler_with(sine(SAMPLE_RATE)), &plain(), events, 0.5);
    assert!(amplitude_at(&audio[0][at(0.1) as usize..], 493.88, SAMPLE_RATE) > 0.4);
}

#[test]
fn a_new_recording_takes_over_and_ends_the_notes_of_the_old_one() {
    let mut sampler = sampler_with(sine(SAMPLE_RATE));
    let loader = sampler.loader();
    let note = Note::new(60, 0).with_voice_id(1);
    let host = TestHost::new(SAMPLE_RATE, 128)
        .with_events(vec![Event::new(0, EventKind::NoteOn { note, velocity: 1.0 })]);
    host.render(&mut sampler, &plain(), &silence(2, 4_800));
    assert!(sampler.sounding_keys().is_down(60));
    assert!(sampler.playhead().get() > 0.0);

    // Double the pitch: what was 440 Hz is 880 Hz in the new recording.
    let higher = SampleBuffer::mono(signals::sine(880.0, 0.5, SAMPLE_RATE, 96_000), SAMPLE_RATE);
    assert!(loader.send(Arc::new(higher)));
    let host = TestHost::new(SAMPLE_RATE, 128).with_events(vec![Event::note_on(1_000, 60, 1.0)]);
    let output = host.render_more(&mut sampler, &plain(), &silence(2, 24_000));

    assert_eq!(peak(&output.audio[0][..1_000]), 0.0, "the old note stopped with its recording");
    assert_eq!(output.events.first(), Some(&Event::new(0, EventKind::VoiceEnded { note })));
    assert!(amplitude_at(&output.audio[0][2_000..], 880.0, SAMPLE_RATE) > 0.4);
    assert!(amplitude_at(&output.audio[0][2_000..], 440.0, SAMPLE_RATE) < 0.01);
}

#[test]
fn golden_the_built_in_sound() {
    let events = vec![
        Event::note_on(0, 60, 0.9),
        Event::note_on(at(0.2), 67, 0.7),
        Event::note_off(at(0.3), 60),
        Event::note_on(at(0.4), 48, 0.8),
        Event::note_off(at(0.7), 67),
        Event::note_off(at(0.9), 48),
    ];
    let audio = play(Sampler::default(), &Settings::default(), events, 1.2);
    assert!(built_in_sample().seconds() > 1.0);
    golden::assert_matches_golden("the-built-in-sound", &audio, SAMPLE_RATE);
}
