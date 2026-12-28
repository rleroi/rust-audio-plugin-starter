//! The note side of the plugin: an arpeggiator.
//!
//! Hold a chord, and its notes are played one after the other, in time with the song. No
//! audio is made here: notes come in, other notes go out, each on its exact sample.
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.

use dsp_kit::keys::{HeldKeys, KeyStates};
use dsp_kit::{
    Event, EventBuffer, EventKind, Note, NoteValue, ProcessContext, ProcessSpec, Processor,
    Readout, Rng, num_frames,
};

/// How many keys can be held at once. More are ignored.
pub const MOST_KEYS: usize = 32;
/// The most octaves a pattern can span.
pub const MOST_OCTAVES: u8 = 4;

/// The order in which the held notes are played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pattern {
    /// From the lowest note to the highest.
    #[default]
    Up,
    /// From the highest note to the lowest.
    Down,
    /// Up and back down again, without playing the ends twice.
    UpDown,
    /// Any of the notes, by chance.
    Random,
}

/// What the DSP needs to know for one block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// How long one step is.
    pub rate: NoteValue,
    pub pattern: Pattern,
    /// Over how many octaves the chord is repeated, 1 to [`MOST_OCTAVES`].
    pub octaves: u8,
    /// How much of a step its note sounds, from 0 to 1. At 1 the notes touch.
    pub gate: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { rate: NoteValue::SIXTEENTH, pattern: Pattern::Up, octaves: 1, gate: 0.5 }
    }
}

/// How many steps a pattern takes before it starts over.
pub fn steps_in_round(pattern: Pattern, num_keys: usize, octaves: u8) -> usize {
    let notes = num_keys * usize::from(octaves.clamp(1, MOST_OCTAVES));
    match pattern {
        // Up to the top and back, without the top and the bottom a second time.
        Pattern::UpDown if notes > 2 => 2 * notes - 2,
        _ => notes,
    }
}

/// The key that step number `step` of a pattern plays, given the held keys from low to high.
///
/// Plain math without memory, so the editor can draw the pattern with the same function
/// that plays it. `chance` only matters for [`Pattern::Random`]: any number, a new one for
/// every step.
pub fn key_at(pattern: Pattern, keys: &[u8], octaves: u8, step: usize, chance: u32) -> Option<u8> {
    let notes = keys.len() * usize::from(octaves.clamp(1, MOST_OCTAVES));
    if notes == 0 {
        return None;
    }
    let step = step % steps_in_round(pattern, keys.len(), octaves);
    let index = match pattern {
        Pattern::Up => step,
        Pattern::Down => notes - 1 - step,
        Pattern::UpDown if step < notes => step,
        Pattern::UpDown => 2 * notes - 2 - step,
        Pattern::Random => chance as usize % notes,
    };
    // The chord, and the same chord again an octave higher, and so on.
    let mut key = usize::from(keys[index % keys.len()]) + 12 * (index / keys.len());
    while key > 127 {
        key -= 12;
    }
    Some(key as u8)
}

/// A key that is held down, and how hard it was hit.
#[derive(Debug, Clone, Copy, Default)]
struct Held {
    key: u8,
    velocity: f32,
}

/// The note that is sounding, and for how long still.
#[derive(Debug, Clone, Copy)]
struct Sounding {
    note: Note,
    samples_left: u64,
}

#[derive(Debug)]
pub struct Arp {
    sample_rate: f32,
    /// The held keys, from low to high. A fixed array: nothing to allocate while playing.
    held: [Held; MOST_KEYS],
    num_held: usize,
    sounding: Option<Sounding>,
    /// Which step of the pattern comes next.
    step: usize,
    /// The number of the step in the song that was handled last.
    last_grid_step: Option<i64>,
    /// The clock that runs while the song does not, in beats.
    own_beats: f64,
    /// Is the song playing? Then its clock counts and not ours.
    song_plays: bool,
    rng: Rng,
    /// The keys of the on-screen keyboard: the editor presses them.
    keyboard: HeldKeys,
    keyboard_known: KeyStates,
    // For the editor to look at: the held keys, the note going out, and the step.
    held_keys: HeldKeys,
    sounding_keys: HeldKeys,
    step_readout: Readout,
}

impl Default for Arp {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            held: [Held::default(); MOST_KEYS],
            num_held: 0,
            sounding: None,
            step: 0,
            last_grid_step: None,
            own_beats: 0.0,
            song_plays: false,
            rng: Rng::new(Self::SEED),
            keyboard: HeldKeys::new(),
            keyboard_known: KeyStates::default(),
            held_keys: HeldKeys::new(),
            sounding_keys: HeldKeys::new(),
            step_readout: Readout::new(),
        }
    }
}

impl Arp {
    const SEED: u32 = 0x5EED;
    /// How hard the on-screen keyboard plays.
    const KEYBOARD_VELOCITY: f32 = 0.8;

    /// A handle for the editor: keys it marks as down count as held.
    pub fn keyboard(&self) -> HeldKeys {
        self.keyboard.clone()
    }

    /// A handle for the editor: the keys that are held, from wherever.
    pub fn held_keys(&self) -> HeldKeys {
        self.held_keys.clone()
    }

    /// A handle for the editor: the note that is going out right now.
    pub fn sounding_keys(&self) -> HeldKeys {
        self.sounding_keys.clone()
    }

    /// A handle for the editor: the number of the step that was played last.
    pub fn step(&self) -> Readout {
        self.step_readout.clone()
    }

    /// A key went down: put it in its place among the held ones.
    fn hold(&mut self, key: u8, velocity: f32) {
        let held = &mut self.held[..self.num_held];
        if let Some(already) = held.iter_mut().find(|held| held.key == key) {
            already.velocity = velocity;
            return;
        }
        if self.num_held == MOST_KEYS {
            return;
        }
        if self.num_held == 0 {
            // A new chord starts its pattern from the beginning. While the song stands
            // still, it also starts right now instead of on the next step of the song.
            self.step = 0;
            if !self.song_plays {
                self.own_beats = 0.0;
                self.last_grid_step = None;
            }
        }
        let place = held.iter().position(|held| held.key > key).unwrap_or(self.num_held);
        self.held.copy_within(place..self.num_held, place + 1);
        self.held[place] = Held { key, velocity };
        self.num_held += 1;
        self.held_keys.set(key, true);
    }

    /// A key was let go.
    fn let_go(&mut self, key: u8) {
        if let Some(place) = self.held[..self.num_held].iter().position(|held| held.key == key) {
            self.held.copy_within(place + 1..self.num_held, place);
            self.num_held -= 1;
            self.held_keys.set(key, false);
        }
    }

    /// Take in one event from the host. Notes are kept; everything else passes through.
    fn receive(&mut self, event: &Event, out: &mut EventBuffer) {
        match event.kind {
            EventKind::NoteOn { note, velocity } => self.hold(note.key, velocity),
            EventKind::NoteOff { note, .. } | EventKind::Choke { note } => self.let_go(note.key),
            EventKind::AllNotesOff | EventKind::AllSoundOff => {
                self.num_held = 0;
                self.held_keys.clear();
                self.stop_sounding(event.offset, out);
                out.push(*event);
            }
            _ => {
                out.push(*event);
            }
        }
    }

    /// End the note that is going out, if there is one.
    fn stop_sounding(&mut self, offset: u32, out: &mut EventBuffer) {
        if let Some(sounding) = self.sounding.take() {
            out.push(Event::new(offset, EventKind::NoteOff { note: sounding.note, velocity: 0.0 }));
            self.sounding_keys.set(sounding.note.key, false);
        }
    }

    /// Play the next note of the pattern.
    fn play_step(
        &mut self,
        offset: u32,
        samples_per_step: f64,
        settings: &Settings,
        out: &mut EventBuffer,
    ) {
        self.stop_sounding(offset, out);
        let mut keys = [0_u8; MOST_KEYS];
        for (key, held) in keys.iter_mut().zip(&self.held[..self.num_held]) {
            *key = held.key;
        }
        let keys = &keys[..self.num_held];
        let chance = self.rng.next_u32();
        let Some(key) = key_at(settings.pattern, keys, settings.octaves, self.step, chance) else {
            return;
        };
        // The note is as loud as the held key it comes from.
        let from = self.held[..self.num_held]
            .iter()
            .find(|held| key >= held.key && (key - held.key) % 12 == 0);
        let velocity = from.map_or(Self::KEYBOARD_VELOCITY, |held| held.velocity);

        let note = Note::new(key, 0);
        out.push(Event::new(offset, EventKind::NoteOn { note, velocity }));
        let samples_left =
            (f64::from(settings.gate.clamp(0.01, 1.0)) * samples_per_step).max(1.0) as u64;
        self.sounding = Some(Sounding { note, samples_left });
        self.sounding_keys.set(key, true);
        self.step_readout.set(self.step as f32);
        self.step =
            (self.step + 1) % steps_in_round(settings.pattern, keys.len(), settings.octaves).max(1);
    }
}

impl Processor for Arp {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        self.reset();
    }

    fn reset(&mut self) {
        // A note that was going out is forgotten here: nothing can be sent from `reset`.
        // Hosts end hanging notes themselves when they stop or jump.
        self.num_held = 0;
        self.sounding = None;
        self.step = 0;
        self.last_grid_step = None;
        self.own_beats = 0.0;
        self.rng = Rng::new(Self::SEED);
        self.keyboard_known = KeyStates::default();
        self.held_keys.clear();
        self.sounding_keys.clear();
        self.step_readout.set(0.0);
    }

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

        let beats_per_sample = ctx.transport.beats_per_sample(self.sample_rate);
        let step_beats = settings.rate.beats();
        let samples_per_step = step_beats / beats_per_sample;
        // While the song plays, steps fall on its grid. While it stands still, a clock of
        // our own runs, so the plugin can be tried out without pressing play.
        let song_beats = ctx.transport.position_beats.filter(|_| ctx.transport.playing);
        self.song_plays = song_beats.is_some();

        // Keys of the on-screen keyboard that went down or up since the last block.
        let (keyboard, mut known) = (self.keyboard.clone(), self.keyboard_known);
        keyboard.changes(&mut known, |key, down| {
            if down {
                self.hold(key, Self::KEYBOARD_VELOCITY);
            } else {
                self.let_go(key);
            }
        });
        self.keyboard_known = known;

        let mut events = ctx.events.iter().peekable();
        for frame in 0..num_frames(audio) {
            let offset = frame as u32;
            while let Some(event) = events.next_if(|event| event.offset <= offset) {
                self.receive(event, ctx.events_out);
            }

            // A note that has sounded for its part of the step ends.
            if let Some(sounding) = &mut self.sounding {
                sounding.samples_left = sounding.samples_left.saturating_sub(1);
                if sounding.samples_left == 0 {
                    self.stop_sounding(offset, ctx.events_out);
                }
            }

            // Which step of the grid is this sample in? A new one: time for the next note.
            let beats = match song_beats {
                Some(start) => start + frame as f64 * beats_per_sample,
                None => self.own_beats,
            };
            self.own_beats += beats_per_sample;
            // The small extra keeps a sample that lies exactly on a step from landing just
            // before it through rounding.
            let grid_step = (beats / step_beats + 1.0e-9).floor() as i64;
            if self.last_grid_step != Some(grid_step) {
                self.last_grid_step = Some(grid_step);
                if self.num_held > 0 {
                    self.play_step(offset, samples_per_step, settings, ctx.events_out);
                }
            }
        }
        // Events past the end of the block should not exist. Do not lose them if they do.
        for event in events {
            self.receive(event, ctx.events_out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(pattern: Pattern, keys: &[u8], octaves: u8) -> Vec<u8> {
        (0..steps_in_round(pattern, keys.len(), octaves))
            .filter_map(|step| key_at(pattern, keys, octaves, step, 0))
            .collect()
    }

    #[test]
    fn the_patterns_play_the_chord_in_their_order() {
        let chord = [60, 64, 67];
        assert_eq!(round(Pattern::Up, &chord, 1), [60, 64, 67]);
        assert_eq!(round(Pattern::Down, &chord, 1), [67, 64, 60]);
        assert_eq!(round(Pattern::UpDown, &chord, 1), [60, 64, 67, 64]);
        assert_eq!(round(Pattern::Up, &chord, 2), [60, 64, 67, 72, 76, 79]);
        assert_eq!(round(Pattern::Down, &chord, 2), [79, 76, 72, 67, 64, 60]);
        // After a round the pattern starts over.
        assert_eq!(key_at(Pattern::UpDown, &chord, 1, 4, 0), Some(60));
    }

    #[test]
    fn small_and_odd_chords_work_too() {
        assert_eq!(key_at(Pattern::Up, &[], 2, 0, 0), None);
        assert_eq!(round(Pattern::UpDown, &[60], 1), [60]);
        assert_eq!(round(Pattern::UpDown, &[60, 64], 1), [60, 64]);
        assert_eq!(round(Pattern::Up, &[120], 3), [120, 120, 120], "no keys above 127");
        assert_eq!(steps_in_round(Pattern::Up, 3, 9), 12, "at most four octaves");
    }

    #[test]
    fn random_only_plays_notes_of_the_chord() {
        let chord = [60, 64, 67];
        let mut rng = Rng::new(1);
        let played: Vec<u8> = (0..200)
            .filter_map(|step| key_at(Pattern::Random, &chord, 2, step, rng.next_u32()))
            .collect();
        assert_eq!(played.len(), 200);
        for key in [60, 64, 67, 72, 76, 79] {
            assert!(played.contains(&key), "{key} never came up");
        }
        assert!(played.iter().all(|key| [60, 64, 67, 72, 76, 79].contains(key)));
    }

    #[test]
    fn held_keys_stay_sorted_whatever_the_order_they_are_pressed_in() {
        let mut arp = Arp::default();
        for key in [67, 60, 72, 64, 60] {
            arp.hold(key, 1.0);
        }
        arp.let_go(72);
        arp.let_go(1); // was never held
        let keys: Vec<u8> = arp.held[..arp.num_held].iter().map(|held| held.key).collect();
        assert_eq!(keys, [60, 64, 67]);
        assert!(arp.held_keys().is_down(64) && !arp.held_keys().is_down(72));
    }
}
