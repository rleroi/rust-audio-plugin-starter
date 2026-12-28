//! The note side of the plugin. This is the file to start in.
//!
//! Plain Rust: it knows nothing about plugins, hosts or windows, which is what makes it
//! easy to test (`tests/dsp.rs` runs it without a DAW).
//!
//! A MIDI effect makes no sound: notes come in, notes go out. As it comes, this one moves
//! every note up or down by a number of semitones. To make it your own, change what
//! `process` does with the events. The `arp` plugin in `examples/` shows the next step:
//! notes of its own, in time with the song.

use dsp_kit::{Event, EventKind, Note, ProcessContext, ProcessSpec, Processor};

/// The parameter values for one block, in the units the DSP works with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    /// How far every note is moved, in semitones.
    pub semitones: i32,
}

#[derive(Debug)]
pub struct TemplateMidiEffect {
    /// For every key that is down: the key that was sent out for it. A note-off must end
    /// the note that its note-on started, even if the setting has changed in between.
    /// Without this, turning the knob while playing leaves notes hanging.
    sent: [Option<u8>; 128],
}

impl Default for TemplateMidiEffect {
    fn default() -> Self {
        Self { sent: [None; 128] }
    }
}

/// The key `semitones` away from `key`, if there is one: keys run from 0 to 127.
pub fn moved(key: u8, semitones: i32) -> Option<u8> {
    u8::try_from(i32::from(key) + semitones).ok().filter(|key| *key <= 127)
}

impl Processor for TemplateMidiEffect {
    type Settings = Settings;

    fn prepare(&mut self, _spec: ProcessSpec) {
        self.reset();
    }

    /// Playback starts over: forget which keys were down.
    fn reset(&mut self) {
        self.sent = [None; 128];
    }

    /// Handle one block. Runs on the audio thread: no allocating, no locking, no waiting.
    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        // This plugin makes no sound of its own.
        for channel in audio.iter_mut() {
            channel.fill(0.0);
        }

        // Every event keeps its place in time: `event.offset` is the sample it happens at.
        for event in ctx.events {
            let kind = match event.kind {
                EventKind::NoteOn { note, velocity } => {
                    let Some(key) = moved(note.key, settings.semitones) else { continue };
                    if let Some(slot) = self.sent.get_mut(usize::from(note.key)) {
                        *slot = Some(key);
                    }
                    EventKind::NoteOn { note: Note { key, ..note }, velocity }
                }
                EventKind::NoteOff { note, velocity } => {
                    let sent = self.sent.get_mut(usize::from(note.key)).and_then(Option::take);
                    let Some(key) = sent else { continue };
                    EventKind::NoteOff { note: Note { key, ..note }, velocity }
                }
                // Everything else (pitch bend, controllers, ...) passes through.
                other => other,
            };
            ctx.events_out.push(Event::new(event.offset, kind));
        }
    }
}
