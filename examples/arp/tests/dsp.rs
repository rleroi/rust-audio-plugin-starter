//! Tests for the notes the plugin sends. Run them with `cargo test -p arp`.

use arp::dsp::{Arp, Pattern, Settings};
use dsp_kit::{Event, EventKind, NoteValue, Transport};
use test_kit::{Conformance, TestHost, silence};

const SAMPLE_RATE: f32 = 48_000.0;
/// A sixteenth note at 120 BPM, in samples.
const STEP: u32 = 6_000;

/// Hold `events` for `seconds` while the song plays at 120 BPM, and return what comes out.
fn play(settings: &Settings, events: Vec<Event>, seconds: f32) -> Vec<Event> {
    let host = TestHost::new(SAMPLE_RATE, 128)
        .with_transport(Transport::playing_at(120.0))
        .with_events(events);
    host.render(&mut Arp::default(), settings, &silence(2, (seconds * SAMPLE_RATE) as usize)).events
}

/// A C major chord, held from the start.
fn chord() -> Vec<Event> {
    vec![Event::note_on(0, 60, 0.9), Event::note_on(0, 64, 0.6), Event::note_on(0, 67, 0.3)]
}

/// When which key starts: `(sample, key)`.
fn starts(events: &[Event]) -> Vec<(u32, u8)> {
    events
        .iter()
        .filter_map(|event| match event.kind {
            EventKind::NoteOn { note, .. } => Some((event.offset, note.key)),
            _ => None,
        })
        .collect()
}

#[test]
fn conformance() {
    Conformance::midi_effect(Arp::default)
        .with_settings("default", Settings::default())
        .with_settings(
            "fast triplets up and down over four octaves, notes touching",
            Settings {
                rate: NoteValue::THIRTY_SECOND.triplet(),
                pattern: Pattern::UpDown,
                octaves: 4,
                gate: 1.0,
            },
        )
        .with_settings(
            "slow, random, short notes",
            Settings {
                rate: NoteValue::QUARTER.dotted(),
                pattern: Pattern::Random,
                octaves: 2,
                gate: 0.01,
            },
        )
        .run();
}

#[test]
fn a_held_chord_is_played_note_by_note_on_the_grid_of_the_song() {
    let events = play(&Settings::default(), chord(), 0.5);
    let expected = [(0, 60), (STEP, 64), (2 * STEP, 67), (3 * STEP, 60)];
    assert_eq!(starts(&events), expected);
}

#[test]
fn every_note_ends_after_its_share_of_the_step() {
    let events = play(&Settings { gate: 0.25, ..Settings::default() }, chord(), 0.5);
    let ends: Vec<(u32, u8)> = events
        .iter()
        .filter_map(|event| match event.kind {
            EventKind::NoteOff { note, .. } => Some((event.offset, note.key)),
            _ => None,
        })
        .collect();
    assert_eq!(ends[..3], [(STEP / 4, 60), (STEP + STEP / 4, 64), (2 * STEP + STEP / 4, 67)]);
}

#[test]
fn notes_never_overlap_even_when_they_touch() {
    let events = play(&Settings { gate: 1.0, ..Settings::default() }, chord(), 1.0);
    let mut sounding = 0;
    for event in &events {
        match event.kind {
            EventKind::NoteOn { .. } => sounding += 1,
            EventKind::NoteOff { .. } => sounding -= 1,
            _ => {}
        }
        assert!((0..=1).contains(&sounding), "{sounding} notes at once at {}", event.offset);
    }
}

#[test]
fn the_notes_are_as_loud_as_the_keys_they_come_from() {
    let events = play(&Settings { octaves: 2, ..Settings::default() }, chord(), 1.0);
    let velocities: Vec<f32> = events
        .iter()
        .filter_map(|event| match event.kind {
            EventKind::NoteOn { velocity, .. } => Some(velocity),
            _ => None,
        })
        .collect();
    assert_eq!(velocities[..6], [0.9, 0.6, 0.3, 0.9, 0.6, 0.3]);
}

#[test]
fn a_key_pressed_between_two_steps_waits_for_the_next_one() {
    let events = play(&Settings::default(), vec![Event::note_on(1_000, 60, 1.0)], 0.3);
    assert_eq!(starts(&events)[0], (STEP, 60));
}

#[test]
fn letting_go_of_all_keys_ends_the_last_note_and_stops() {
    let mut events = chord();
    events.extend([60, 64, 67].map(|key| Event::note_off(STEP + 100, key)));
    let events = play(&Settings { gate: 1.0, ..Settings::default() }, events, 0.5);
    assert_eq!(starts(&events), [(0, 60), (STEP, 64)]);
    let last = events.last().map(|event| (event.offset, event.kind));
    assert!(
        matches!(last, Some((offset, EventKind::NoteOff { note, .. })) if offset == 2 * STEP && note.key == 64)
    );
}

#[test]
fn a_new_chord_starts_the_pattern_from_its_lowest_note() {
    let mut events = chord();
    events.extend([60, 64, 67].map(|key| Event::note_off(STEP + 100, key)));
    events
        .extend([Event::note_on(3 * STEP + 100, 50, 1.0), Event::note_on(3 * STEP + 100, 53, 1.0)]);
    let events = play(&Settings::default(), events, 1.0);
    assert_eq!(starts(&events)[2..4], [(4 * STEP, 50), (5 * STEP, 53)]);
}

#[test]
fn while_the_song_stands_still_the_first_note_comes_at_once() {
    let host = TestHost::new(SAMPLE_RATE, 128).with_events(vec![Event::note_on(1_000, 60, 1.0)]);
    let events = host.render(&mut Arp::default(), &Settings::default(), &silence(2, 24_000)).events;
    // Without a tempo from the host, 120 BPM is assumed.
    assert_eq!(starts(&events)[..3], [(1_000, 60), (1_000 + STEP, 60), (1_000 + 2 * STEP, 60)]);
}

#[test]
fn other_events_pass_through_untouched() {
    let bend = Event::new(500, EventKind::PitchBend { channel: 0, value: 0.5 });
    let events = play(&Settings::default(), vec![bend], 0.1);
    assert_eq!(events, [bend]);
}

#[test]
fn no_sound_comes_out() {
    let host = TestHost::new(SAMPLE_RATE, 128).with_events(chord());
    let input = vec![vec![0.5; 4_800]; 2];
    let output = host.render(&mut Arp::default(), &Settings::default(), &input);
    assert!(output.audio.iter().all(|channel| channel.iter().all(|sample| *sample == 0.0)));
}

#[test]
fn the_on_screen_keyboard_holds_keys_too() {
    let mut arp = Arp::default();
    let (keyboard, sounding) = (arp.keyboard(), arp.sounding_keys());
    let host = TestHost::new(SAMPLE_RATE, 128);
    host.render(&mut arp, &Settings::default(), &silence(2, 128));

    keyboard.set(72, true);
    let output = host.render_more(
        &mut arp,
        &Settings { gate: 1.0, ..Settings::default() },
        &silence(2, 1_000),
    );
    assert_eq!(starts(&output.events), [(0, 72)]);
    assert!(sounding.is_down(72) && arp.held_keys().is_down(72));

    keyboard.set(72, false);
    host.render_more(&mut arp, &Settings::default(), &silence(2, 2 * STEP as usize));
    assert!(!sounding.is_down(72) && !arp.held_keys().is_down(72));
}
