//! The audio side of the plugin: a recording, played from the keyboard.
//!
//! Every key plays the recording at another speed, which also changes its pitch: the oldest
//! trick in sampling. The recording itself comes from another thread through a
//! `dsp_kit::handoff`, because loading a file is far too slow for the audio thread.
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.

use dsp_kit::adsr::{Adsr, AdsrSettings};
use dsp_kit::handoff::{Receiver, Sender, handoff};
use dsp_kit::keys::{HeldKeys, KeyStates};
use dsp_kit::math::{lerp, semitones_to_ratio};
use dsp_kit::sample::SampleBuffer;
use dsp_kit::voice::Voices;
use dsp_kit::{
    Event, EventBuffer, EventKind, Note, ProcessContext, ProcessSpec, Processor, Readout, Smoother,
    Tail, num_frames,
};
use std::f32::consts::TAU;
use std::sync::Arc;

/// How many notes can sound at once.
pub const VOICES: usize = 16;
/// How far the pitch wheel bends, in semitones.
pub const BEND_SEMITONES: f32 = 2.0;

/// A recording, shared between the threads that load, play and draw it.
pub type Sample = Arc<SampleBuffer>;

/// What the DSP needs to know for one block of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The key that plays the recording at its own pitch.
    pub root_key: u8,
    /// Fine tuning, in semitones.
    pub tune_semitones: f32,
    /// How long a note takes to fade in, in milliseconds.
    pub attack_ms: f32,
    /// How long a note takes to fade out after its key is let go, in milliseconds.
    pub release_ms: f32,
    /// The output level as a gain factor.
    pub volume: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { root_key: 60, tune_semitones: 0.0, attack_ms: 1.0, release_ms: 150.0, volume: 0.7 }
    }
}

/// The sound a fresh instance plays until a file is loaded: a plucked string, middle C.
pub fn built_in_sample() -> SampleBuffer {
    const SAMPLE_RATE: f32 = 48_000.0;
    let pitch = Note::new(60, 0).frequency_hz();
    let samples = (0..(1.5 * SAMPLE_RATE) as usize)
        .map(|index| {
            let seconds = index as f32 / SAMPLE_RATE;
            // A few overtones, the higher ones dying away faster, as on a real string.
            let tone: f32 = (1..=6)
                .map(|overtone| {
                    let overtone = overtone as f32;
                    (TAU * pitch * overtone * seconds).sin() * (-3.0 * overtone * seconds).exp()
                        / overtone
                })
                .sum();
            // A soft start and a soft end, so nothing clicks.
            let fade = (seconds * 400.0).min(1.0) * ((1.5 - seconds) * 20.0).min(1.0);
            0.6 * tone * fade
        })
        .collect();
    SampleBuffer::mono(samples, SAMPLE_RATE)
}

/// One voice: a place in the recording, and how fast it moves.
#[derive(Debug, Clone)]
struct Voice {
    position: f64,
    /// Semitones away from the root key.
    semitones: f32,
    velocity: f32,
    envelope: Adsr,
    /// The sample of the current block at which the note ended, once it has.
    ended_at: Option<u32>,
    /// Counts up with every note: the highest number is the newest voice.
    started: u64,
}

impl Voice {
    fn new() -> Self {
        Self {
            position: 0.0,
            semitones: 0.0,
            velocity: 0.0,
            envelope: Adsr::new(),
            ended_at: None,
            started: 0,
        }
    }

    fn stop(&mut self) {
        self.ended_at = None;
        self.envelope.reset();
    }
}

#[derive(Debug)]
pub struct Sampler {
    sample_rate: f32,
    /// Where new recordings arrive, and the other end to send them from.
    incoming: Receiver<Sample>,
    loader: Sender<Sample>,
    voices: Voices<Voice>,
    notes_started: u64,
    /// The pitch wheel, in semitones, gliding.
    bend: Smoother,
    volume: Smoother,
    /// Scratch space for one block: the two output channels, and how much faster the
    /// pitch wheel makes every sample go.
    left: Vec<f32>,
    right: Vec<f32>,
    bend_speeds: Vec<f32>,
    release_ms: f32,
    /// The keys of the on-screen keyboard: the editor presses them, this plays them.
    keyboard: HeldKeys,
    keyboard_known: KeyStates,
    // For the editor to look at: the keys that sound, and where the newest note is in
    // the recording (0 to 1, or negative when nothing plays).
    sounding: HeldKeys,
    playhead: Readout,
}

impl Default for Sampler {
    fn default() -> Self {
        let (loader, incoming) = handoff();
        // Never silent out of the box: start with a sound of our own.
        loader.send(Arc::new(built_in_sample()));
        let playhead = Readout::new();
        playhead.set(-1.0);
        Self {
            sample_rate: 48_000.0,
            incoming,
            loader,
            voices: Voices::new(VOICES, Voice::new),
            notes_started: 0,
            bend: Smoother::linear(5.0),
            volume: Smoother::linear(20.0),
            left: Vec::new(),
            right: Vec::new(),
            bend_speeds: Vec::new(),
            release_ms: Settings::default().release_ms,
            keyboard: HeldKeys::new(),
            keyboard_known: KeyStates::default(),
            sounding: HeldKeys::new(),
            playhead,
        }
    }
}

impl Sampler {
    /// How hard the on-screen keyboard plays.
    const KEYBOARD_VELOCITY: f32 = 0.8;

    /// The way to give this sampler a new recording, from any thread but the audio thread.
    pub fn loader(&self) -> Sender<Sample> {
        self.loader.clone()
    }

    /// A handle for the editor: keys it marks as down are played.
    pub fn keyboard(&self) -> HeldKeys {
        self.keyboard.clone()
    }

    /// A handle for the editor: the keys that are sounding right now.
    pub fn sounding_keys(&self) -> HeldKeys {
        self.sounding.clone()
    }

    /// A handle for the editor: where the newest note is in the recording, from 0 to 1.
    /// Negative while nothing plays.
    pub fn playhead(&self) -> Readout {
        self.playhead.clone()
    }

    /// Carry out one event.
    fn handle(&mut self, kind: EventKind, offset: u32, settings: &Settings, out: &mut EventBuffer) {
        let mut ended = |note: Note| {
            out.push(Event::new(offset, EventKind::VoiceEnded { note }));
        };
        match kind {
            EventKind::NoteOn { note, velocity } => {
                if let Some(started) = self.voices.start(note) {
                    self.notes_started += 1;
                    let voice = started.voice;
                    voice.position = 0.0;
                    voice.semitones = f32::from(note.key) - f32::from(settings.root_key);
                    voice.velocity = velocity;
                    voice.ended_at = None;
                    voice.started = self.notes_started;
                    // A voice taken from another note starts over at once: a short click
                    // at most, and only when all voices are busy.
                    voice.envelope.reset();
                    voice.envelope.note_on();
                    if let Some(stolen) = started.stolen {
                        ended(stolen);
                    }
                }
            }
            EventKind::NoteOff { note, .. } => {
                for voice in self.voices.release(&note) {
                    voice.envelope.note_off();
                }
            }
            EventKind::AllNotesOff => {
                for voice in self.voices.release_all() {
                    voice.envelope.note_off();
                }
            }
            EventKind::Choke { note } => {
                for voice in self.voices.matching_mut(&note) {
                    voice.stop();
                }
                self.voices.stop(&note, ended);
            }
            EventKind::AllSoundOff => self.stop_everything(offset, out),
            EventKind::PitchBend { value, .. } => self.bend.set_target(value * BEND_SEMITONES),
            _ => {}
        }
    }

    fn stop_everything(&mut self, offset: u32, out: &mut EventBuffer) {
        for voice in self.voices.all_mut() {
            voice.stop();
        }
        self.voices.stop_all(|note| {
            out.push(Event::new(offset, EventKind::VoiceEnded { note }));
        });
    }

    /// Add the sound of all voices for the samples `start..end` to the scratch buffers.
    fn render(&mut self, start: usize, end: usize, settings: &Settings) {
        let Some(sample) = self.incoming.get() else { return };
        let envelope = AdsrSettings {
            attack_ms: settings.attack_ms,
            decay_ms: 0.0,
            sustain: 1.0,
            release_ms: settings.release_ms,
        };
        let length = sample.len() as f64;
        let (left, right) = (&mut self.left[start..end], &mut self.right[start..end]);
        // The pitch wheel moves all voices alike: work out its part once, for every sample.
        let bend_speeds = &mut self.bend_speeds[start..end];
        self.bend.fill(bend_speeds);
        for speed in bend_speeds.iter_mut() {
            *speed = semitones_to_ratio(*speed);
        }

        for (_, voice) in self.voices.sounding_mut() {
            voice.envelope.set(&envelope, self.sample_rate);
            let step = sample.step(voice.semitones + settings.tune_semitones, self.sample_rate);
            let samples = left.iter_mut().zip(right.iter_mut()).zip(bend_speeds.iter());
            for (index, ((left, right), bend_speed)) in samples.enumerate() {
                let level = voice.envelope.next() * voice.velocity;
                // Over when the fade-out is done, or when the recording is.
                if !voice.envelope.is_active() || voice.position >= length {
                    voice.envelope.reset();
                    voice.ended_at = Some((start + index) as u32);
                    break;
                }
                *left += sample.read(0, voice.position) * level;
                *right += sample.read(1, voice.position) * level;
                voice.position += step * f64::from(*bend_speed);
            }
        }
    }

    /// Voices whose note is over are free again, and the host hears about it.
    fn free_finished(&mut self, out: &mut EventBuffer) {
        self.voices.free_finished(
            |voice| voice.ended_at.is_some(),
            |note, voice| {
                let offset = voice.ended_at.take().unwrap_or(0);
                out.push(Event::new(offset, EventKind::VoiceEnded { note }));
            },
        );
    }
}

impl Processor for Sampler {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        self.bend.prepare(spec.sample_rate);
        self.volume.prepare(spec.sample_rate);
        self.left.resize(spec.max_block_size, 0.0);
        self.right.resize(spec.max_block_size, 0.0);
        self.bend_speeds.resize(spec.max_block_size, 1.0);
        self.reset();
    }

    fn reset(&mut self) {
        for voice in self.voices.all_mut() {
            voice.stop();
        }
        self.voices.stop_all(|_| {});
        self.bend.reset();
        self.volume.reset();
        self.keyboard_known = KeyStates::default();
        self.sounding.clear();
        self.playhead.set(-1.0);
    }

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        let frames = num_frames(audio).min(self.left.len());
        self.release_ms = settings.release_ms;
        self.left[..frames].fill(0.0);
        self.right[..frames].fill(0.0);

        // A new recording? Switch to it: no waiting, no memory management. The notes that
        // were playing the old one end here.
        if self.incoming.update() {
            self.stop_everything(0, ctx.events_out);
        }

        // Keys of the on-screen keyboard that went down or up since the last block.
        let (keyboard, mut known) = (self.keyboard.clone(), self.keyboard_known);
        keyboard.changes(&mut known, |key, down| {
            let note = Note::new(key, 0);
            let kind = if down {
                EventKind::NoteOn { note, velocity: Self::KEYBOARD_VELOCITY }
            } else {
                EventKind::NoteOff { note, velocity: 0.0 }
            };
            self.handle(kind, 0, settings, ctx.events_out);
        });
        self.keyboard_known = known;

        // Play up to the next event, carry it out, play on: notes start on their sample.
        let mut position = 0;
        for event in ctx.events {
            let offset = (event.offset as usize).min(frames);
            self.render(position, offset, settings);
            position = offset;
            self.free_finished(ctx.events_out);
            self.handle(event.kind, event.offset, settings, ctx.events_out);
        }
        self.render(position, frames, settings);
        self.free_finished(ctx.events_out);

        // For the editor: what sounds, and where the newest note is.
        self.sounding.clear();
        let mut newest: Option<&Voice> = None;
        for (note, voice) in self.voices.sounding() {
            self.sounding.set(note.key, true);
            if newest.is_none_or(|newest| voice.started > newest.started) {
                newest = Some(voice);
            }
        }
        let length = self.incoming.get().map_or(0, |sample| sample.len()).max(1) as f64;
        self.playhead.set(newest.map_or(-1.0, |voice| (voice.position / length) as f32));

        // Mix down to what the host asked for: stereo, or mono.
        self.volume.set_target(settings.volume);
        let mixed = self.left.iter().zip(&self.right);
        match audio {
            [left, right, ..] => {
                for ((left, right), (ours_left, ours_right)) in
                    left.iter_mut().zip(right.iter_mut()).zip(mixed)
                {
                    let volume = self.volume.next();
                    *left = ours_left * volume;
                    *right = ours_right * volume;
                }
            }
            [mono] => {
                for (sample, (ours_left, ours_right)) in mono.iter_mut().zip(mixed) {
                    *sample = lerp(*ours_left, *ours_right, 0.5) * self.volume.next();
                }
            }
            [] => {}
        }
    }

    fn tail(&self) -> Tail {
        // After the last key is let go, the notes still fade out.
        Tail::Samples((1.5 * self.release_ms * 0.001 * self.sample_rate) as u32 + 64)
    }
}
