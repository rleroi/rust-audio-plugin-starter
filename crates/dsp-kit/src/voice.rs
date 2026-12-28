//! Playing several notes at once: who gets which voice.

use crate::events::Note;

/// A fixed number of voices, and the bookkeeping of which note each one plays.
///
/// A polyphonic instrument is the same small synthesizer many times over: one *voice* per
/// sounding note. `Voices` hands out voices to new notes, finds the voice of a note that is
/// let go, and decides which note has to make room when all voices are busy ("stealing").
/// What a voice *is* (its oscillators, filters, envelopes) is entirely up to you.
///
/// ```
/// use dsp_kit::Note;
/// use dsp_kit::voice::Voices;
///
/// #[derive(Default)]
/// struct MyVoice {
///     frequency_hz: f32,
/// }
///
/// // Allocates: make it once, outside of `process`.
/// let mut voices = Voices::new(8, MyVoice::default);
///
/// // A key goes down.
/// let note = Note::new(69, 0);
/// if let Some(started) = voices.start(note) {
///     started.voice.frequency_hz = note.frequency_hz();
/// }
///
/// // Every sample (or block): let all sounding voices play.
/// for (_note, voice) in voices.sounding_mut() {
///     assert_eq!(voice.frequency_hz, 440.0);
/// }
///
/// // The key is let go: tell its voice, which may ring out.
/// for _voice in voices.release(&note) {}
///
/// // After each block: give back the voices that have died away.
/// voices.free_finished(|_voice| true, |_ended_note, _voice| {});
/// assert_eq!(voices.sounding_count(), 0);
/// ```
#[derive(Debug, Clone)]
pub struct Voices<V> {
    slots: Vec<Slot<V>>,
    /// Counts started notes, to know which voice is the oldest.
    started: u64,
}

#[derive(Debug, Clone)]
struct Slot<V> {
    voice: V,
    /// The note this voice plays, if any.
    note: Option<Note>,
    /// The key was let go: the voice is ringing out.
    released: bool,
    /// The value of the counter when the note started.
    age: u64,
}

/// What [`Voices::start`] hands back.
#[derive(Debug)]
pub struct Started<'a, V> {
    /// The voice for the new note. If it was `stolen`, it is still in the middle of that
    /// note: restart it gently (an envelope that rises from its current level does not click).
    pub voice: &'a mut V,
    /// The note that had to make room, when every voice was busy.
    pub stolen: Option<Note>,
}

impl<V> Voices<V> {
    /// `count` voices, each made by `make`. Allocates: call it outside of `process`.
    pub fn new(count: usize, mut make: impl FnMut() -> V) -> Self {
        let slot = |_| Slot { voice: make(), note: None, released: false, age: 0 };
        Self { slots: (0..count).map(slot).collect(), started: 0 }
    }

    /// How many voices there are.
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// How many voices are playing a note right now (held or ringing out).
    pub fn sounding_count(&self) -> usize {
        self.slots.iter().filter(|slot| slot.note.is_some()).count()
    }

    /// Give `note` a voice.
    ///
    /// A free voice if there is one. Otherwise the note that was let go the longest ago has
    /// to make room, and failing that the oldest note that is still held. `None` only when
    /// there are no voices at all.
    pub fn start(&mut self, note: Note) -> Option<Started<'_, V>> {
        self.started += 1;
        let age = self.started;
        // Free voices first, then released ones, then held ones; the oldest within each.
        let rank =
            |slot: &Slot<V>| (slot.note.is_some(), slot.note.is_some() && !slot.released, slot.age);
        let slot = self.slots.iter_mut().min_by_key(|slot| rank(slot))?;
        let stolen = slot.note.replace(note);
        slot.released = false;
        slot.age = age;
        Some(Started { voice: &mut slot.voice, stolen })
    }

    /// The voices that `note` refers to and whose key is still down, marked as released.
    /// Tell each one to start its release (`envelope.note_off()`).
    pub fn release<'a>(&'a mut self, note: &'a Note) -> impl Iterator<Item = &'a mut V> + 'a {
        self.slots.iter_mut().filter_map(move |slot| {
            let held = !slot.released && slot.note.is_some_and(|playing| playing.matches(note));
            held.then(|| {
                slot.released = true;
                &mut slot.voice
            })
        })
    }

    /// All voices whose key is still down, marked as released: for "all notes off".
    pub fn release_all(&mut self) -> impl Iterator<Item = &mut V> + '_ {
        self.slots.iter_mut().filter_map(|slot| {
            let held = !slot.released && slot.note.is_some();
            held.then(|| {
                slot.released = true;
                &mut slot.voice
            })
        })
    }

    /// The sounding voices that `note` refers to, held or ringing out: for expression
    /// events such as pressure and per-note pitch bend.
    pub fn matching_mut<'a>(&'a mut self, note: &'a Note) -> impl Iterator<Item = &'a mut V> + 'a {
        self.slots.iter_mut().filter_map(move |slot| {
            slot.note.is_some_and(|playing| playing.matches(note)).then_some(&mut slot.voice)
        })
    }

    /// Every voice that is playing a note, with that note.
    pub fn sounding_mut(&mut self) -> impl Iterator<Item = (Note, &mut V)> + '_ {
        self.slots.iter_mut().filter_map(|slot| slot.note.map(|note| (note, &mut slot.voice)))
    }

    /// Every voice that is playing a note, with that note.
    pub fn sounding(&self) -> impl Iterator<Item = (Note, &V)> + '_ {
        self.slots.iter().filter_map(|slot| slot.note.map(|note| (note, &slot.voice)))
    }

    /// Every voice, sounding or not: for settings that all of them share.
    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut V> + '_ {
        self.slots.iter_mut().map(|slot| &mut slot.voice)
    }

    /// Give back the voices that have finished: `is_finished` is asked for every sounding
    /// voice (usually "has its envelope died away?"), and `ended` is handed each one that
    /// has, with the note it played.
    pub fn free_finished(
        &mut self,
        mut is_finished: impl FnMut(&V) -> bool,
        mut ended: impl FnMut(Note, &mut V),
    ) {
        for slot in &mut self.slots {
            if let Some(note) = slot.note
                && is_finished(&slot.voice)
            {
                slot.note = None;
                slot.released = false;
                ended(note, &mut slot.voice);
            }
        }
    }

    /// Take the voices of `note` away at once, without a release: `ended` is told each note.
    /// Silence the voices themselves through [`matching_mut`](Self::matching_mut) first.
    pub fn stop(&mut self, note: &Note, mut ended: impl FnMut(Note)) {
        for slot in &mut self.slots {
            if let Some(playing) = slot.note
                && playing.matches(note)
            {
                slot.note = None;
                slot.released = false;
                ended(playing);
            }
        }
    }

    /// Take every voice away at once: `ended` is told each note that was playing.
    pub fn stop_all(&mut self, mut ended: impl FnMut(Note)) {
        for slot in &mut self.slots {
            if let Some(note) = slot.note.take() {
                ended(note);
            }
            slot.released = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, Clone, PartialEq)]
    struct Probe {
        key: u8,
    }

    fn voices(count: usize) -> Voices<Probe> {
        Voices::new(count, Probe::default)
    }

    fn play(voices: &mut Voices<Probe>, key: u8) -> Option<Note> {
        let started = voices.start(Note::new(key, 0))?;
        started.voice.key = key;
        started.stolen
    }

    fn keys(voices: &Voices<Probe>) -> Vec<u8> {
        let mut keys: Vec<u8> = voices.sounding().map(|(note, _)| note.key).collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn notes_get_free_voices_while_there_are_any() {
        let mut voices = voices(3);
        assert_eq!(play(&mut voices, 60), None);
        assert_eq!(play(&mut voices, 64), None);
        assert_eq!(play(&mut voices, 67), None);
        assert_eq!(keys(&voices), [60, 64, 67]);
        assert_eq!(voices.sounding_count(), 3);
        assert_eq!(voices.capacity(), 3);
    }

    #[test]
    fn when_all_are_busy_the_oldest_note_makes_room() {
        let mut voices = voices(2);
        play(&mut voices, 60);
        play(&mut voices, 64);
        assert_eq!(play(&mut voices, 67), Some(Note::new(60, 0)));
        assert_eq!(keys(&voices), [64, 67]);
    }

    #[test]
    fn a_note_that_is_ringing_out_makes_room_before_one_that_is_held() {
        let mut voices = voices(2);
        play(&mut voices, 60);
        play(&mut voices, 64);
        assert_eq!(voices.release(&Note::new(64, 0)).count(), 1);
        assert_eq!(play(&mut voices, 67), Some(Note::new(64, 0)), "the newer, but released");
        assert_eq!(keys(&voices), [60, 67]);
    }

    #[test]
    fn releasing_reaches_the_voice_once_and_keeps_it_sounding() {
        let mut voices = voices(4);
        play(&mut voices, 60);
        let note = Note::new(60, 0);
        assert_eq!(voices.release(&note).map(|voice| voice.key).collect::<Vec<_>>(), [60]);
        assert_eq!(voices.release(&note).count(), 0, "already released");
        assert_eq!(voices.matching_mut(&note).count(), 1, "still there for expression");
        assert_eq!(voices.sounding_count(), 1);

        let mut ended = Vec::new();
        voices.free_finished(|_| true, |note, _| ended.push(note));
        assert_eq!(ended, [note]);
        assert_eq!(voices.sounding_count(), 0);
    }

    #[test]
    fn only_finished_voices_are_given_back() {
        let mut voices = voices(4);
        play(&mut voices, 60);
        play(&mut voices, 72);
        voices.free_finished(|voice| voice.key == 72, |_, _| {});
        assert_eq!(keys(&voices), [60]);
    }

    #[test]
    fn the_same_key_twice_gets_two_voices_told_apart_by_their_ids() {
        let mut voices = voices(4);
        for id in [1, 2] {
            if let Some(started) = voices.start(Note::new(60, 0).with_voice_id(id)) {
                started.voice.key = id as u8;
            }
        }
        let second = Note::new(60, 0).with_voice_id(2);
        assert_eq!(voices.release(&second).map(|voice| voice.key).collect::<Vec<_>>(), [2]);
        // Without an id, a note-off means every note on that key.
        assert_eq!(voices.release(&Note::new(60, 0)).count(), 1);
    }

    #[test]
    fn everything_can_be_released_or_stopped_at_once() {
        let mut voices = voices(4);
        play(&mut voices, 60);
        play(&mut voices, 64);
        assert_eq!(voices.release_all().count(), 2);
        assert_eq!(voices.release_all().count(), 0);
        assert_eq!(voices.sounding_count(), 2);

        let mut ended = 0;
        voices.stop(&Note::new(60, 0), |_| ended += 1);
        assert_eq!((ended, voices.sounding_count()), (1, 1));
        voices.stop_all(|_| ended += 1);
        assert_eq!((ended, voices.sounding_count()), (2, 0));
        assert_eq!(voices.all_mut().count(), 4);
    }

    #[test]
    fn without_any_voices_there_is_nothing_to_start() {
        let mut none: Voices<Probe> = voices(0);
        assert!(none.start(Note::new(60, 0)).is_none());
    }
}
