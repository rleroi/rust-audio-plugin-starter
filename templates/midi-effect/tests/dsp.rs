//! Tests for what the plugin does with notes. They run the DSP directly: no DAW, no window.
//!
//! Run them with `cargo test -p template-midi-effect`.

use dsp_kit::{Event, EventKind};
use template_midi_effect::dsp::{Settings, TemplateMidiEffect, moved};
use test_kit::{Conformance, TestHost, silence};

const SAMPLE_RATE: f32 = 48_000.0;

/// The checks every plugin should pass: the same result for every block size, no memory
/// allocation on the audio thread, and more. Give it the settings where things are most
/// likely to go wrong: the defaults and the extremes.
#[test]
fn conformance() {
    Conformance::midi_effect(TemplateMidiEffect::default)
        .with_settings("default", Settings::default())
        .with_settings("two octaves up", Settings { semitones: 24 })
        .with_settings("two octaves down", Settings { semitones: -24 })
        .run();
}

/// A test of your own: send events, look at what comes out.
#[test]
fn notes_are_moved_and_keep_their_place_in_time() {
    let events = vec![Event::note_on(100, 60, 0.8), Event::note_off(5_000, 60)];
    let host = TestHost::new(SAMPLE_RATE, 128).with_events(events);
    let output = host.render(
        &mut TemplateMidiEffect::default(),
        &Settings { semitones: 7 },
        &silence(2, 9_600),
    );
    assert_eq!(output.events, [Event::note_on(100, 67, 0.8), Event::note_off(5_000, 67)]);
}

#[test]
fn a_note_ends_on_the_key_it_started_on_even_if_the_setting_changed() {
    let events = vec![Event::note_on(0, 60, 1.0), Event::note_off(9_000, 60)];
    let host = TestHost::new(SAMPLE_RATE, 128).with_events(events);
    // The knob is turned while the key is down.
    let settings_at =
        |position: usize| Settings { semitones: if position < 4_800 { 12 } else { -5 } };
    let output =
        host.render_automated(&mut TemplateMidiEffect::default(), settings_at, &silence(2, 9_600));
    let last = output.events.last().map(|event| event.kind);
    assert!(matches!(last, Some(EventKind::NoteOff { note, .. }) if note.key == 72));
}

#[test]
fn notes_that_would_leave_the_keyboard_are_dropped() {
    assert_eq!(moved(60, 12), Some(72));
    assert_eq!(moved(120, 12), None);
    assert_eq!(moved(5, -12), None);
}
