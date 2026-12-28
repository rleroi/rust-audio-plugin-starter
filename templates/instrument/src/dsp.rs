//! The sound of the plugin. This is the file to start in.
//!
//! Plain Rust: it knows nothing about plugins, hosts or windows, which is what makes it
//! easy to test (`tests/dsp.rs` runs it without a DAW).
//!
//! As it comes, this instrument plays one oscillator per note, shaped by an envelope. To
//! make it your own, change what a `Voice` is made of and what its `render` does. The
//! `synth` and `sampler` plugins in `examples/` show where this can go: filters, per-note
//! expression, recordings.

use dsp_kit::adsr::{Adsr, AdsrSettings};
use dsp_kit::keys::{HeldKeys, KeyStates};
use dsp_kit::osc::{Oscillator, Waveform};
use dsp_kit::voice::Voices;
use dsp_kit::{
    Event, EventBuffer, EventKind, Note, ProcessContext, ProcessSpec, Processor, Smoother, Tail,
    num_frames,
};

/// How many notes can sound at once.
pub const VOICES: usize = 8;

/// The parameter values for one block of audio, in the units the DSP works with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// How long a note takes to fade in, in milliseconds.
    pub attack_ms: f32,
    /// How long a note takes to fade out after its key is let go, in milliseconds.
    pub release_ms: f32,
    /// The output level as a gain factor.
    pub volume: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { attack_ms: 5.0, release_ms: 200.0, volume: 0.5 }
    }
}

/// One voice: everything that exists once per sounding note.
#[derive(Debug, Clone)]
struct Voice {
    oscillator: Oscillator,
    envelope: Adsr,
    velocity: f32,
    /// The sample of the current block at which the note died away, once it has.
    ended_at: Option<u32>,
}

impl Voice {
    fn new() -> Self {
        Self { oscillator: Oscillator::new(), envelope: Adsr::new(), velocity: 0.0, ended_at: None }
    }

    /// A key went down: begin a note.
    fn start(&mut self, note: Note, velocity: f32, sample_rate: f32) {
        self.oscillator.set_waveform(Waveform::Triangle);
        self.oscillator.set_frequency(note.frequency_hz(), sample_rate);
        self.velocity = velocity;
        self.ended_at = None;
        // A voice that was silent starts its wave from the beginning. One that is taken
        // over from another note carries on, so the takeover does not click.
        if !self.envelope.is_active() {
            self.oscillator.reset();
        }
        self.envelope.note_on();
    }

    /// Silence at once.
    fn stop(&mut self) {
        self.ended_at = None;
        self.envelope.reset();
    }

    /// Add this voice's sound to `output`, which starts at sample `start` of the block.
    fn render(&mut self, output: &mut [f32], start: usize) {
        for (index, sample) in output.iter_mut().enumerate() {
            let level = self.envelope.next();
            if !self.envelope.is_active() {
                self.ended_at = Some((start + index) as u32);
                break;
            }
            *sample += self.oscillator.next() * level * self.velocity;
        }
    }
}

#[derive(Debug)]
pub struct TemplateInstrument {
    sample_rate: f32,
    /// Hands out voices to notes, and takes the oldest one when all are busy.
    voices: Voices<Voice>,
    volume: Smoother,
    /// Scratch space for one block: the sum of all voices.
    mix: Vec<f32>,
    release_ms: f32,
    /// The keys of the on-screen keyboard: the editor presses them, this plays them.
    keyboard: HeldKeys,
    keyboard_known: KeyStates,
    /// The keys that are sounding, for the editor to light up.
    sounding: HeldKeys,
}

impl Default for TemplateInstrument {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            // Made here and not in `prepare`: creating voices allocates.
            voices: Voices::new(VOICES, Voice::new),
            volume: Smoother::linear(20.0),
            mix: Vec::new(),
            release_ms: Settings::default().release_ms,
            keyboard: HeldKeys::new(),
            keyboard_known: KeyStates::default(),
            sounding: HeldKeys::new(),
        }
    }
}

impl TemplateInstrument {
    /// A handle for the editor: keys it marks as down are played.
    pub fn keyboard(&self) -> HeldKeys {
        self.keyboard.clone()
    }

    /// A handle for the editor: the keys that are sounding right now.
    pub fn sounding_keys(&self) -> HeldKeys {
        self.sounding.clone()
    }

    /// Carry out one event. `offset` is where in the block it happens.
    fn handle(&mut self, kind: EventKind, offset: u32, out: &mut EventBuffer) {
        // The host wants to hear when a voice ends.
        let mut ended = |note: Note| {
            out.push(Event::new(offset, EventKind::VoiceEnded { note }));
        };
        match kind {
            EventKind::NoteOn { note, velocity } => {
                if let Some(started) = self.voices.start(note) {
                    started.voice.start(note, velocity, self.sample_rate);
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
            EventKind::AllSoundOff => {
                for voice in self.voices.all_mut() {
                    voice.stop();
                }
                self.voices.stop_all(ended);
            }
            // Pitch bend, pressure, controllers: see the `synth` example.
            _ => {}
        }
    }

    /// Add the sound of all voices for the samples `start..end` of the block.
    fn render(&mut self, start: usize, end: usize, settings: &Settings) {
        let envelope = AdsrSettings {
            attack_ms: settings.attack_ms,
            decay_ms: 0.0,
            sustain: 1.0,
            release_ms: settings.release_ms,
        };
        for (_, voice) in self.voices.sounding_mut() {
            voice.envelope.set(&envelope, self.sample_rate);
            voice.render(&mut self.mix[start..end], start);
        }
    }

    /// Voices whose note has died away are free again, and the host hears about it.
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

impl Processor for TemplateInstrument {
    type Settings = Settings;

    /// The sample rate is known: get ready. This is the place to allocate memory.
    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        self.volume.prepare(spec.sample_rate);
        self.mix.resize(spec.max_block_size, 0.0);
        self.reset();
    }

    /// Playback starts over: silence everything.
    fn reset(&mut self) {
        for voice in self.voices.all_mut() {
            voice.stop();
        }
        self.voices.stop_all(|_| {});
        self.volume.reset();
        self.keyboard_known = KeyStates::default();
        self.sounding.clear();
    }

    /// Make one block of audio. Runs on the audio thread: no allocating, no locking, no
    /// waiting.
    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        let frames = num_frames(audio).min(self.mix.len());
        self.release_ms = settings.release_ms;
        self.mix[..frames].fill(0.0);

        // Keys of the on-screen keyboard that went down or up since the last block.
        let (keyboard, mut known) = (self.keyboard.clone(), self.keyboard_known);
        keyboard.changes(&mut known, |key, down| {
            let note = Note::new(key, 0);
            let kind = if down {
                EventKind::NoteOn { note, velocity: 0.8 }
            } else {
                EventKind::NoteOff { note, velocity: 0.0 }
            };
            self.handle(kind, 0, ctx.events_out);
        });
        self.keyboard_known = known;

        // Notes start exactly where the host says, not at the start of the block: play up
        // to the next event, carry it out, play on.
        let mut position = 0;
        for event in ctx.events {
            let offset = (event.offset as usize).min(frames);
            self.render(position, offset, settings);
            position = offset;
            self.free_finished(ctx.events_out);
            self.handle(event.kind, event.offset, ctx.events_out);
        }
        self.render(position, frames, settings);
        self.free_finished(ctx.events_out);

        self.sounding.clear();
        for (note, _) in self.voices.sounding() {
            self.sounding.set(note.key, true);
        }

        // The same sound on every output channel, at the volume that was asked for.
        self.volume.set_target(settings.volume);
        for frame in 0..frames {
            let sample = self.mix[frame] * self.volume.next();
            for channel in audio.iter_mut() {
                channel[frame] = sample;
            }
        }
    }

    /// After the last key is let go, the notes still fade out: tell the host for how long.
    fn tail(&self) -> Tail {
        Tail::Samples((1.5 * self.release_ms * 0.001 * self.sample_rate) as u32 + 64)
    }
}
