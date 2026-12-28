//! Tests for the sound of the plugin. Run them with `cargo test -p synth`.

use dsp_kit::adsr::AdsrSettings;
use dsp_kit::osc::Waveform;
use dsp_kit::{Event, EventKind, Note};
use synth::dsp::{CUTOFF_MODULATION, Settings, Synth, VOICES};
use test_kit::measure::{amplitude_at, peak, rms_db};
use test_kit::{Conformance, TestHost, golden, silence};

const SAMPLE_RATE: f32 = 48_000.0;

/// A plain sound for measuring: a sine, the filter wide open and not moving.
fn plain() -> Settings {
    Settings {
        waveform: Waveform::Sine,
        cutoff_octaves: 10.0,
        resonance: 0.707,
        envelope_octaves: 0.0,
        envelope: AdsrSettings { attack_ms: 1.0, decay_ms: 100.0, sustain: 1.0, release_ms: 50.0 },
        ..Settings::default()
    }
}

/// Play `events` for `seconds` and return the left and right channel.
fn play(settings: &Settings, events: Vec<Event>, seconds: f32) -> Vec<Vec<f32>> {
    let frames = (seconds * SAMPLE_RATE) as usize;
    let host = TestHost::new(SAMPLE_RATE, 128).with_events(events);
    host.render(&mut Synth::default(), settings, &silence(2, frames)).audio
}

fn at(seconds: f32) -> u32 {
    (seconds * SAMPLE_RATE) as u32
}

fn on_channel(offset: u32, key: u8, channel: u8) -> Event {
    Event::new(offset, EventKind::NoteOn { note: Note::new(key, channel), velocity: 0.8 })
}

#[test]
fn conformance() {
    Conformance::instrument(Synth::default)
        .with_settings("default", Settings::default())
        .with_settings(
            "square, whistling filter, slow envelope",
            Settings {
                waveform: Waveform::Square,
                cutoff_octaves: 2.0,
                resonance: 20.0,
                envelope_octaves: 8.0,
                envelope: AdsrSettings {
                    attack_ms: 400.0,
                    decay_ms: 2_000.0,
                    sustain: 0.2,
                    release_ms: 3_000.0,
                },
                bend_semitones: 48.0,
                volume: 1.0,
            },
        )
        .with_settings(
            "everything at its shortest",
            Settings {
                envelope: AdsrSettings {
                    attack_ms: 0.0,
                    decay_ms: 0.0,
                    sustain: 0.0,
                    release_ms: 0.0,
                },
                cutoff_octaves: 0.0,
                envelope_octaves: -10.0,
                ..Settings::default()
            },
        )
        .run();
}

#[test]
fn silent_until_a_key_goes_down_and_then_at_the_pitch_of_the_key() {
    let audio = play(&plain(), vec![Event::note_on(at(0.1), 69, 1.0)], 0.6);
    assert!(peak(&audio[0][..at(0.1) as usize]) == 0.0, "sound before the note");
    let held = &audio[0][at(0.2) as usize..];
    assert!(amplitude_at(held, 440.0, SAMPLE_RATE) > 0.1);
    assert!(amplitude_at(held, 466.16, SAMPLE_RATE) < 0.005, "not the key next to it");
}

#[test]
fn a_note_starts_at_its_exact_sample() {
    // In the middle of a block of 128.
    let audio = play(&plain(), vec![Event::note_on(1_000, 69, 1.0)], 0.1);
    let first = audio[0].iter().position(|sample| sample.abs() > 0.0);
    assert!(matches!(first, Some(1_001..=1_003)), "first sound at {first:?}");
}

#[test]
fn letting_go_lets_the_note_die_away() {
    let events = vec![Event::note_on(0, 60, 1.0), Event::note_off(at(0.2), 60)];
    let audio = play(&plain(), events, 0.5);
    assert!(rms_db(&audio[0][at(0.1) as usize..at(0.2) as usize]) > -30.0);
    assert!(peak(&audio[0][at(0.2) as usize..at(0.21) as usize]) > 0.01, "no hard cut");
    assert!(peak(&audio[0][at(0.35) as usize..]) < 1.0e-4, "silent after the release");
}

#[test]
fn a_harder_hit_is_louder() {
    let soft = play(&plain(), vec![Event::note_on(0, 60, 0.25)], 0.2);
    let hard = play(&plain(), vec![Event::note_on(0, 60, 1.0)], 0.2);
    let difference = rms_db(&hard[0]) - rms_db(&soft[0]);
    assert!((difference - 12.04).abs() < 0.1, "{difference} dB");
}

#[test]
fn a_chord_sounds_all_its_notes() {
    let events = [57, 61, 64].iter().map(|key| Event::note_on(0, *key, 0.8)).collect();
    let audio = play(&plain(), events, 0.6);
    let held = &audio[0][at(0.1) as usize..];
    for frequency in [220.0, 277.18, 329.63] {
        assert!(amplitude_at(held, frequency, SAMPLE_RATE) > 0.05, "{frequency} Hz is missing");
    }
}

#[test]
fn more_notes_than_voices_never_breaks_and_the_newest_notes_win() {
    let mut events: Vec<Event> = (0..VOICES as u8 + 8)
        .map(|index| Event::note_on(u32::from(index) * 100, 40 + index, 1.0))
        .collect();
    // The last key is A4.
    events.push(Event::note_on(at(0.1), 69, 1.0));
    let audio = play(&plain(), events, 0.6);
    assert!(audio.iter().all(|channel| channel.iter().all(|sample| sample.abs() < 4.0)));
    assert!(amplitude_at(&audio[0][at(0.2) as usize..], 440.0, SAMPLE_RATE) > 0.05);
}

#[test]
fn the_filter_takes_away_the_overtones() {
    let open = Settings { waveform: Waveform::Saw, ..plain() };
    let closed = Settings { cutoff_octaves: 4.0, ..open }; // 320 Hz
    let overtone = |settings: &Settings| {
        let audio = play(settings, vec![Event::note_on(0, 45, 1.0)], 0.6); // 110 Hz
        amplitude_at(&audio[0][at(0.1) as usize..], 1_760.0, SAMPLE_RATE)
    };
    assert!(
        overtone(&open) > 8.0 * overtone(&closed),
        "{} and {}",
        overtone(&open),
        overtone(&closed)
    );
}

#[test]
fn the_envelope_opens_the_filter_at_the_start_of_a_note() {
    let settings = Settings {
        waveform: Waveform::Saw,
        cutoff_octaves: 3.0,
        envelope_octaves: 6.0,
        envelope: AdsrSettings { attack_ms: 1.0, decay_ms: 150.0, sustain: 0.0, release_ms: 50.0 },
        volume: 1.0,
        ..plain()
    };
    // Only the filter differs, so compare with the same note without envelope on the filter.
    let closed = Settings { envelope_octaves: 0.0, ..settings };
    let bright = play(&settings, vec![Event::note_on(0, 45, 1.0)], 0.05);
    let dull = play(&closed, vec![Event::note_on(0, 45, 1.0)], 0.05);
    let overtone =
        |audio: &[Vec<f32>]| amplitude_at(&audio[0][at(0.005) as usize..], 1_760.0, SAMPLE_RATE);
    assert!(
        overtone(&bright) > 5.0 * overtone(&dull),
        "{} and {}",
        overtone(&bright),
        overtone(&dull)
    );
}

#[test]
fn the_pitch_wheel_bends_only_the_notes_of_its_channel() {
    // MPE in one test: two notes on two channels, one wheel moves.
    let events = vec![
        on_channel(0, 69, 1),
        on_channel(0, 57, 2),
        Event::new(0, EventKind::PitchBend { channel: 1, value: 1.0 }),
    ];
    let audio = play(&Settings { bend_semitones: 12.0, ..plain() }, events, 0.6);
    let held = &audio[0][at(0.1) as usize..];
    assert!(amplitude_at(held, 880.0, SAMPLE_RATE) > 0.05, "channel 1 is an octave up");
    assert!(amplitude_at(held, 440.0, SAMPLE_RATE) < 0.005);
    assert!(amplitude_at(held, 220.0, SAMPLE_RATE) > 0.05, "channel 2 stays where it is");
}

#[test]
fn per_note_tuning_and_pan_reach_one_note_only() {
    let high = Note::new(69, 0).with_voice_id(1);
    let low = Note::new(57, 0).with_voice_id(2);
    let events = vec![
        Event::new(0, EventKind::NoteOn { note: high, velocity: 0.8 }),
        Event::new(0, EventKind::NoteOn { note: low, velocity: 0.8 }),
        Event::new(0, EventKind::Tuning { note: high, semitones: 12.0 }),
        Event::new(0, EventKind::Pan { note: low, pan: -1.0 }),
    ];
    let audio = play(&plain(), events, 0.6);
    let (left, right) = (&audio[0][at(0.1) as usize..], &audio[1][at(0.1) as usize..]);
    assert!(amplitude_at(left, 880.0, SAMPLE_RATE) > 0.03, "tuned an octave up");
    assert!(amplitude_at(left, 220.0, SAMPLE_RATE) > 0.05, "the low note, all the way left");
    assert!(amplitude_at(right, 220.0, SAMPLE_RATE) < 0.001);
    assert!(amplitude_at(right, 880.0, SAMPLE_RATE) > 0.03, "the high note stays in the middle");
}

#[test]
fn pressing_harder_opens_the_filter_of_that_note() {
    let settings = Settings { waveform: Waveform::Saw, cutoff_octaves: 3.0, ..plain() };
    let note = Note::new(45, 0);
    let pressed =
        vec![Event::note_on(0, 45, 1.0), Event::new(0, EventKind::Pressure { note, value: 1.0 })];
    let overtone = |events: Vec<Event>| {
        let audio = play(&settings, events, 0.6);
        amplitude_at(&audio[0][at(0.1) as usize..], 880.0, SAMPLE_RATE)
    };
    let (with, without) = (overtone(pressed), overtone(vec![Event::note_on(0, 45, 1.0)]));
    assert!(with > 3.0 * without, "{with} and {without}");
}

#[test]
fn the_host_can_modulate_the_cutoff_of_one_voice() {
    let settings = Settings { waveform: Waveform::Saw, cutoff_octaves: 3.0, ..plain() };
    let note = Note::new(45, 0).with_voice_id(7);
    let on = Event::new(0, EventKind::NoteOn { note, velocity: 1.0 });
    let modulation = |voice_id| {
        Event::new(
            0,
            EventKind::VoiceModulation {
                voice_id,
                param: CUTOFF_MODULATION,
                normalized_offset: 0.4,
            },
        )
    };
    let overtone = |events: Vec<Event>| {
        let audio = play(&settings, events, 0.6);
        amplitude_at(&audio[0][at(0.1) as usize..], 880.0, SAMPLE_RATE)
    };
    let plain = overtone(vec![on]);
    assert!(overtone(vec![on, modulation(7)]) > 3.0 * plain, "four octaves up for voice 7");
    assert!((overtone(vec![on, modulation(8)]) - plain).abs() < 1.0e-4, "another voice: no change");
}

#[test]
fn the_host_hears_when_a_voice_ends() {
    let note = Note::new(60, 0).with_voice_id(3);
    let events = vec![
        Event::new(0, EventKind::NoteOn { note, velocity: 1.0 }),
        Event::new(at(0.1), EventKind::NoteOff { note, velocity: 0.0 }),
    ];
    let host = TestHost::new(SAMPLE_RATE, 128).with_events(events);
    let output = host.render(&mut Synth::default(), &plain(), &silence(2, at(0.5) as usize));
    let ended: Vec<&Event> = output
        .events
        .iter()
        .filter(|event| matches!(event.kind, EventKind::VoiceEnded { .. }))
        .collect();
    assert_eq!(ended.len(), 1);
    assert!(matches!(ended[0].kind, EventKind::VoiceEnded { note: ended } if ended == note));
    assert!(ended[0].offset > at(0.1) && ended[0].offset < at(0.3), "at {}", ended[0].offset);
}

#[test]
fn choking_a_note_silences_it_at_once() {
    let note = Note::new(60, 0);
    let events = vec![Event::note_on(0, 60, 1.0), Event::new(at(0.1), EventKind::Choke { note })];
    let audio = play(&plain(), events, 0.2);
    assert!(peak(&audio[0][at(0.1) as usize..]) == 0.0);
}

#[test]
fn the_on_screen_keyboard_plays_notes() {
    let mut synth = Synth::default();
    let keyboard = synth.keyboard();
    let sounding = synth.sounding_keys();
    let host = TestHost::new(SAMPLE_RATE, 128);
    host.render(&mut synth, &plain(), &silence(2, 128));

    keyboard.set(69, true);
    let held = host.render_more(&mut synth, &plain(), &silence(2, at(0.3) as usize));
    assert!(amplitude_at(&held.audio[0][at(0.1) as usize..], 440.0, SAMPLE_RATE) > 0.1);
    assert!(sounding.is_down(69), "the editor can light up the key");

    keyboard.set(69, false);
    let released = host.render_more(&mut synth, &plain(), &silence(2, at(0.3) as usize));
    assert!(peak(&released.audio[0][at(0.2) as usize..]) < 1.0e-4);
    assert!(!sounding.is_down(69));
    assert_eq!(synth.sounding_count(), 0);
}

#[test]
fn golden_a_short_phrase() {
    let events = vec![
        Event::note_on(0, 45, 0.9),
        Event::note_on(at(0.15), 57, 0.7),
        Event::note_on(at(0.30), 60, 0.8),
        Event::note_on(at(0.30), 64, 0.8),
        Event::note_off(at(0.40), 45),
        Event::note_off(at(0.45), 57),
        Event::note_off(at(0.60), 60),
        Event::note_off(at(0.60), 64),
    ];
    let audio = play(&Settings::default(), events, 1.2);
    golden::assert_matches_golden("a-short-phrase", &audio, SAMPLE_RATE);
}
