//! Notes and other things that happen at a precise moment inside an audio block.

use crate::math::midi_note_to_hz;

/// Identifies one sounding note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Note {
    /// MIDI key number, `0..=127`. Middle C is 60.
    pub key: u8,
    /// MIDI channel, `0..=15`.
    pub channel: u8,
    /// A unique id for this particular note, if the host provides one.
    ///
    /// Hosts that support per-note modulation (CLAP) use it to tell overlapping notes on the
    /// same key apart. An event that carries an id means *that* note, whatever its key and
    /// channel say: see [`matches`](Self::matches).
    pub voice_id: Option<i32>,
}

impl Note {
    pub const fn new(key: u8, channel: u8) -> Self {
        Self { key, channel, voice_id: None }
    }

    #[must_use]
    pub const fn with_voice_id(mut self, voice_id: i32) -> Self {
        self.voice_id = Some(voice_id);
        self
    }

    /// The pitch of this key in Hz, in standard tuning (A4 = 440 Hz).
    pub fn frequency_hz(&self) -> f32 {
        midi_note_to_hz(f32::from(self.key))
    }

    /// Do both refer to the same sounding note?
    ///
    /// When both sides have a voice id, the ids decide: hosts may address a note by its id
    /// alone. Otherwise key and channel must match (some hosts leave the id out of note-off
    /// events).
    ///
    /// Use this, rather than `==`, to find the voice a note-off or an expression event is
    /// meant for.
    pub fn matches(&self, other: &Note) -> bool {
        match (self.voice_id, other.voice_id) {
            (Some(a), Some(b)) => a == b,
            _ => self.key == other.key && self.channel == other.channel,
        }
    }
}

/// An [`EventKind`] together with the moment it happens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    /// The sample index inside the current block at which this event happens.
    pub offset: u32,
    pub kind: EventKind,
}

impl Event {
    pub const fn new(offset: u32, kind: EventKind) -> Self {
        Self { offset, kind }
    }

    /// A note-on on channel 0. Handy in tests.
    pub const fn note_on(offset: u32, key: u8, velocity: f32) -> Self {
        Self::new(offset, EventKind::NoteOn { note: Note::new(key, 0), velocity })
    }

    /// A note-off on channel 0. Handy in tests.
    pub const fn note_off(offset: u32, key: u8) -> Self {
        Self::new(offset, EventKind::NoteOff { note: Note::new(key, 0), velocity: 0.0 })
    }
}

/// What happened.
///
/// All values use musical ranges rather than raw MIDI numbers: velocities and pressures are
/// `0.0..=1.0`, pitch bend is `-1.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum EventKind {
    /// A key went down.
    NoteOn { note: Note, velocity: f32 },
    /// A key was released. The note may ring out (release phase).
    NoteOff { note: Note, velocity: f32 },
    /// Stop this note right now, without a release.
    Choke { note: Note },
    /// Release every note, as if all keys were let go. The notes may ring out.
    AllNotesOff,
    /// Silence everything right now, without a release.
    AllSoundOff,

    // --- Per-note expression (MPE controllers, CLAP and VST3 note expression) ---
    /// Per-note pressure (polyphonic aftertouch), `0.0..=1.0`.
    Pressure { note: Note, value: f32 },
    /// Per-note pitch offset in semitones.
    Tuning { note: Note, semitones: f32 },
    /// Per-note brightness (MPE "slide"), `0.0..=1.0`.
    Brightness { note: Note, value: f32 },
    /// Per-note volume as a gain factor, `1.0` = unchanged.
    Volume { note: Note, gain: f32 },
    /// Per-note panning, `-1.0` (left) to `1.0` (right).
    Pan { note: Note, pan: f32 },

    // --- Per-voice parameter modulation (CLAP) ---
    /// One voice gets its own offset for a parameter, in normalized (`0..=1`) parameter units.
    VoiceModulation { voice_id: i32, param: u32, normalized_offset: f32 },
    /// The base value of a per-voice modulatable parameter changed.
    ParamBaseChanged { param: u32, normalized_value: f32 },

    // --- Channel-wide MIDI ---
    /// Pitch wheel, `-1.0..=1.0`. How many semitones that means is up to the instrument.
    PitchBend { channel: u8, value: f32 },
    /// Channel pressure (monophonic aftertouch), `0.0..=1.0`.
    ChannelPressure { channel: u8, value: f32 },
    /// A MIDI control change, value `0.0..=1.0`. Controller 1 is the mod wheel.
    ControlChange { channel: u8, controller: u8, value: f32 },
    /// A MIDI program change.
    ProgramChange { channel: u8, program: u8 },

    // --- Sent by the plugin ---
    /// Tell the host that a voice has finished sounding. Instruments that support per-voice
    /// modulation must send this so the host can free its modulation resources.
    VoiceEnded { note: Note },
}

/// A fixed-size list of outgoing events.
///
/// It never grows: when it is full, new events are dropped. That keeps it safe to use on the
/// audio thread.
#[derive(Debug, Clone, Default)]
pub struct EventBuffer {
    events: Vec<Event>,
}

impl EventBuffer {
    /// Room for 512 events per block, more than enough for almost everything.
    pub const DEFAULT_CAPACITY: usize = 512;

    /// Allocates. Create it once, outside of `process`.
    pub fn with_capacity(capacity: usize) -> Self {
        Self { events: Vec::with_capacity(capacity) }
    }

    /// Add an event, keeping the buffer sorted by offset. Events with the same offset stay in
    /// the order they were pushed.
    ///
    /// Returns `false` (and drops the event) when the buffer is full.
    pub fn push(&mut self, event: Event) -> bool {
        if self.events.len() == self.events.capacity() {
            return false;
        }
        // Almost always the new event belongs at the end, so search from the back.
        let position = self
            .events
            .iter()
            .rposition(|existing| existing.offset <= event.offset)
            .map_or(0, |index| index + 1);
        self.events.insert(position, event);
        true
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }

    pub fn as_slice(&self) -> &[Event] {
        &self.events
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Event> {
        self.events.iter()
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.events.capacity()
    }
}

impl<'a> IntoIterator for &'a EventBuffer {
    type Item = &'a Event;
    type IntoIter = std::slice::Iter<'a, Event>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_keeps_events_sorted_and_stable() {
        let mut buffer = EventBuffer::with_capacity(8);
        assert!(buffer.push(Event::note_on(10, 60, 1.0)));
        assert!(buffer.push(Event::note_on(5, 61, 1.0)));
        assert!(buffer.push(Event::note_off(10, 60)));
        assert!(buffer.push(Event::note_on(10, 62, 1.0)));

        let offsets: Vec<u32> = buffer.iter().map(|event| event.offset).collect();
        assert_eq!(offsets, [5, 10, 10, 10]);
        // Same offset: first pushed comes first.
        assert_eq!(buffer.as_slice()[1], Event::note_on(10, 60, 1.0));
        assert_eq!(buffer.as_slice()[2], Event::note_off(10, 60));
        assert_eq!(buffer.as_slice()[3], Event::note_on(10, 62, 1.0));
    }

    #[test]
    fn full_buffer_drops_events_instead_of_growing() {
        let mut buffer = EventBuffer::with_capacity(2);
        assert!(buffer.push(Event::note_on(0, 60, 1.0)));
        assert!(buffer.push(Event::note_on(1, 61, 1.0)));
        assert!(!buffer.push(Event::note_on(2, 62, 1.0)));
        assert_eq!(buffer.len(), 2);
        assert_eq!(buffer.capacity(), 2);
    }

    #[test]
    fn notes_match_on_voice_id_when_both_have_one_and_on_key_and_channel_otherwise() {
        let note = Note::new(60, 0).with_voice_id(7);
        assert!(note.matches(&Note::new(60, 0)));
        assert!(note.matches(&Note::new(60, 0).with_voice_id(7)));
        assert!(!note.matches(&Note::new(60, 0).with_voice_id(8)));
        assert!(!note.matches(&Note::new(61, 0)));
        assert!(!note.matches(&Note::new(60, 1)));
        // An id alone is enough: the host need not repeat key and channel.
        assert!(note.matches(&Note::new(0, 0).with_voice_id(7)));
    }

    #[test]
    fn a4_is_440_hz() {
        assert!((Note::new(69, 0).frequency_hz() - 440.0).abs() < 1e-3);
    }
}
