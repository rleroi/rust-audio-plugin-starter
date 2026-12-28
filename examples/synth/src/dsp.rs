//! The audio side of the plugin: a synthesizer with sixteen voices.
//!
//! Every voice is the same small chain: an oscillator, a filter that an envelope opens and
//! closes, and the same envelope shaping the loudness. `dsp_kit::voice::Voices` keeps track
//! of which note each voice plays.
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.

use dsp_kit::adsr::{Adsr, AdsrSettings};
use dsp_kit::filters::Svf;
use dsp_kit::keys::{HeldKeys, KeyStates};
use dsp_kit::math::{lerp, semitones_to_ratio};
use dsp_kit::osc::{Oscillator, Waveform};
use dsp_kit::voice::Voices;
use dsp_kit::{
    Event, EventBuffer, EventKind, Note, ProcessContext, ProcessSpec, Processor, Smoother, Tail,
    num_frames,
};

/// How many notes can sound at once.
pub const VOICES: usize = 16;
/// The lowest cutoff frequency, in Hz.
pub const LOWEST_CUTOFF_HZ: f32 = 20.0;
/// How far the cutoff reaches above that, in octaves: up to 20 kHz.
pub const CUTOFF_OCTAVES: f32 = 10.0;
/// The id under which a host can modulate the cutoff of single voices (CLAP hosts can).
pub const CUTOFF_MODULATION: u32 = 0;

/// The cutoff frequency in Hz that is `octaves` above the lowest one.
pub fn cutoff_hz(octaves: f32) -> f32 {
    LOWEST_CUTOFF_HZ * 2.0_f32.powf(octaves.clamp(0.0, CUTOFF_OCTAVES))
}

/// What the DSP needs to know for one block of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub waveform: Waveform,
    /// The cutoff of the filter, in octaves above [`LOWEST_CUTOFF_HZ`]. In octaves and not
    /// in Hz, so that moving it by some amount sounds the same anywhere in the range.
    pub cutoff_octaves: f32,
    /// How strongly the filter emphasizes its cutoff: 0.707 is flat.
    pub resonance: f32,
    /// How far the envelope opens the filter, in octaves.
    pub envelope_octaves: f32,
    pub envelope: AdsrSettings,
    /// How far the pitch wheel bends, in semitones. MPE controllers expect 48.
    pub bend_semitones: f32,
    /// The output level as a gain factor.
    pub volume: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            waveform: Waveform::Saw,
            cutoff_octaves: 5.0,
            resonance: 1.5,
            envelope_octaves: 3.0,
            envelope: AdsrSettings::default(),
            bend_semitones: 2.0,
            volume: 0.5,
        }
    }
}

/// One voice: everything that exists once per sounding note.
#[derive(Debug, Clone)]
struct Voice {
    oscillator: Oscillator,
    filter: Svf,
    envelope: Adsr,
    /// The pitch of the key, in Hz.
    key_hz: f32,
    /// The MIDI channel of the note: pitch bend and pressure arrive per channel.
    channel: u8,
    velocity: f32,
    /// How far this note is bent away from its key, in semitones, gliding.
    bend: Smoother,
    // Per-note expression, as MPE controllers and some hosts send it.
    tuning_semitones: f32,
    pressure: f32,
    brightness: f32,
    gain: f32,
    pan: f32,
    /// The host's modulation of the cutoff for this voice alone, in octaves.
    cutoff_offset_octaves: f32,
    /// The sample of the current block at which the note died away, once it has.
    ended_at: Option<u32>,
}

impl Voice {
    fn new() -> Self {
        Self {
            oscillator: Oscillator::new(),
            filter: Svf::new(),
            envelope: Adsr::new(),
            key_hz: 440.0,
            channel: 0,
            velocity: 0.0,
            bend: Smoother::linear(5.0),
            tuning_semitones: 0.0,
            pressure: 0.0,
            brightness: 0.5,
            gain: 1.0,
            pan: 0.0,
            cutoff_offset_octaves: 0.0,
            ended_at: None,
        }
    }

    /// Begin a note. If this voice was taken from another note it keeps its level and the
    /// phase of its oscillator, so that taking it over does not click.
    fn start(&mut self, note: Note, velocity: f32) {
        self.key_hz = note.frequency_hz();
        self.channel = note.channel;
        self.velocity = velocity;
        self.bend.reset();
        self.tuning_semitones = 0.0;
        self.pressure = 0.0;
        self.brightness = 0.5;
        self.gain = 1.0;
        self.pan = 0.0;
        self.cutoff_offset_octaves = 0.0;
        self.ended_at = None;
        if !self.envelope.is_active() {
            self.oscillator.reset();
            self.filter.reset();
        }
        self.envelope.note_on();
    }

    /// Silence at once.
    fn stop(&mut self) {
        self.ended_at = None;
        self.envelope.reset();
    }

    /// Add this voice's sound for one stretch of samples to `left` and `right`.
    /// `cutoffs` holds the cutoff setting in octaves for every sample, and `start` says
    /// where in the block the stretch begins.
    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        start: usize,
        left: &mut [f32],
        right: &mut [f32],
        cutoffs: &[f32],
        settings: &Settings,
        channel_bend: f32,
        sample_rate: f32,
    ) {
        self.envelope.set(&settings.envelope, sample_rate);
        self.oscillator.set_waveform(settings.waveform);
        self.bend.set_target(self.tuning_semitones + channel_bend * settings.bend_semitones);
        // Pressing harder and sliding up both open the filter further.
        let expression_octaves = 2.0 * self.pressure + 4.0 * (self.brightness - 0.5);
        let offset_octaves = self.cutoff_offset_octaves + expression_octaves;
        // Constant-power panning: the same loudness wherever the note sits.
        let angle = (self.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        let level = self.velocity * self.gain;
        let (left_gain, right_gain) = (level * angle.cos(), level * angle.sin());

        let samples = left.iter_mut().zip(right.iter_mut()).zip(cutoffs);
        for (index, ((left, right), cutoff)) in samples.enumerate() {
            let envelope = self.envelope.next();
            if !self.envelope.is_active() {
                // Died away: remember when, and leave the rest of the stretch alone.
                self.ended_at = Some((start + index) as u32);
                break;
            }
            let pitch = self.key_hz * semitones_to_ratio(self.bend.next());
            self.oscillator.set_frequency(pitch, sample_rate);

            let octaves = cutoff + settings.envelope_octaves * envelope + offset_octaves;
            self.filter.set(cutoff_hz(octaves), settings.resonance, sample_rate);

            let sample = self.filter.lowpass(self.oscillator.next()) * envelope;
            *left += sample * left_gain;
            *right += sample * right_gain;
        }
    }
}

#[derive(Debug)]
pub struct Synth {
    sample_rate: f32,
    voices: Voices<Voice>,
    /// The position of the pitch wheel per MIDI channel, from -1 to 1.
    channel_bend: [f32; 16],
    cutoff: Smoother,
    volume: Smoother,
    /// Scratch space for one block: the cutoff per sample, and the two output channels.
    cutoffs: Vec<f32>,
    left: Vec<f32>,
    right: Vec<f32>,
    /// The keys of the on-screen keyboard: the editor presses them, this plays them.
    keyboard: HeldKeys,
    keyboard_known: KeyStates,
    /// The keys that are sounding, for the editor to light up.
    sounding: HeldKeys,
    /// The release time of the last block, for the tail.
    release_ms: f32,
}

impl Default for Synth {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            // Made here and not in `prepare`: creating voices allocates.
            voices: Voices::new(VOICES, Voice::new),
            channel_bend: [0.0; 16],
            cutoff: Smoother::linear(20.0),
            volume: Smoother::linear(20.0),
            cutoffs: Vec::new(),
            left: Vec::new(),
            right: Vec::new(),
            keyboard: HeldKeys::new(),
            keyboard_known: KeyStates::default(),
            sounding: HeldKeys::new(),
            release_ms: AdsrSettings::default().release_ms,
        }
    }
}

impl Synth {
    /// How hard the on-screen keyboard plays.
    const KEYBOARD_VELOCITY: f32 = 0.8;
    /// Sixteen voices at full level would be far too loud: leave room.
    const HEADROOM: f32 = 0.5;

    /// A handle for the editor: keys it marks as down are played.
    pub fn keyboard(&self) -> HeldKeys {
        self.keyboard.clone()
    }

    /// A handle for the editor: the keys that are sounding right now.
    pub fn sounding_keys(&self) -> HeldKeys {
        self.sounding.clone()
    }

    /// How many voices are in use.
    pub fn sounding_count(&self) -> usize {
        self.voices.sounding_count()
    }

    /// Carry out one event. `offset` is where in the block it happens, for the events this
    /// sends back to the host.
    fn handle(&mut self, kind: EventKind, offset: u32, out: &mut EventBuffer) {
        // The host wants to hear when a voice ends, so it can stop modulating it.
        let mut ended = |note: Note| {
            out.push(Event::new(offset, EventKind::VoiceEnded { note }));
        };
        match kind {
            EventKind::NoteOn { note, velocity } => {
                if let Some(started) = self.voices.start(note) {
                    started.voice.start(note, velocity);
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

            // Expression for one note.
            EventKind::Tuning { note, semitones } => {
                for voice in self.voices.matching_mut(&note) {
                    voice.tuning_semitones = semitones;
                }
            }
            EventKind::Pressure { note, value } => {
                for voice in self.voices.matching_mut(&note) {
                    voice.pressure = value;
                }
            }
            EventKind::Brightness { note, value } => {
                for voice in self.voices.matching_mut(&note) {
                    voice.brightness = value;
                }
            }
            EventKind::Volume { note, gain } => {
                for voice in self.voices.matching_mut(&note) {
                    voice.gain = gain;
                }
            }
            EventKind::Pan { note, pan } => {
                for voice in self.voices.matching_mut(&note) {
                    voice.pan = pan;
                }
            }
            EventKind::VoiceModulation {
                voice_id,
                param: CUTOFF_MODULATION,
                normalized_offset,
            } => {
                // The host speaks in fractions of the parameter's range. The cutoff
                // parameter is in octaves, so that is simply a number of octaves.
                let note = Note::new(0, 0).with_voice_id(voice_id);
                for voice in self.voices.matching_mut(&note) {
                    voice.cutoff_offset_octaves = normalized_offset * CUTOFF_OCTAVES;
                }
            }

            // Expression for a whole MIDI channel. An MPE controller gives every note a
            // channel of its own, which makes these per-note as well.
            EventKind::PitchBend { channel, value } => {
                if let Some(bend) = self.channel_bend.get_mut(usize::from(channel)) {
                    *bend = value;
                }
            }
            EventKind::ChannelPressure { channel, value } => {
                for (_, voice) in
                    self.voices.sounding_mut().filter(|(note, _)| note.channel == channel)
                {
                    voice.pressure = value;
                }
            }
            // Controller 74 is the "slide" of MPE controllers.
            EventKind::ControlChange { channel, controller: 74, value } => {
                for (_, voice) in
                    self.voices.sounding_mut().filter(|(note, _)| note.channel == channel)
                {
                    voice.brightness = value;
                }
            }
            _ => {}
        }
    }

    /// Add the sound of all voices for the samples `start..end` to the scratch buffers.
    fn render(&mut self, start: usize, end: usize, settings: &Settings) {
        let cutoffs = &self.cutoffs[start..end];
        let (left, right) = (&mut self.left[start..end], &mut self.right[start..end]);
        for (_, voice) in self.voices.sounding_mut() {
            let bend = self.channel_bend.get(usize::from(voice.channel)).copied().unwrap_or(0.0);
            voice.render(start, left, right, cutoffs, settings, bend, self.sample_rate);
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

impl Processor for Synth {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        for voice in self.voices.all_mut() {
            voice.bend.prepare(spec.sample_rate);
        }
        self.cutoff.prepare(spec.sample_rate);
        self.volume.prepare(spec.sample_rate);
        self.cutoffs.resize(spec.max_block_size, 0.0);
        self.left.resize(spec.max_block_size, 0.0);
        self.right.resize(spec.max_block_size, 0.0);
        self.reset();
    }

    fn reset(&mut self) {
        for voice in self.voices.all_mut() {
            voice.stop();
        }
        self.voices.stop_all(|_| {});
        self.channel_bend = [0.0; 16];
        self.cutoff.reset();
        self.volume.reset();
        self.sounding.clear();
        // Keys that are held on screen right now play again after a reset.
        self.keyboard_known = KeyStates::default();
    }

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        let frames = num_frames(audio).min(self.cutoffs.len());
        self.release_ms = settings.envelope.release_ms;
        self.cutoff.set_target(settings.cutoff_octaves);
        self.cutoff.fill(&mut self.cutoffs[..frames]);
        self.left[..frames].fill(0.0);
        self.right[..frames].fill(0.0);

        // Keys of the on-screen keyboard that went down or up since the last block.
        let (keyboard, mut known) = (self.keyboard.clone(), self.keyboard_known);
        keyboard.changes(&mut known, |key, down| {
            let note = Note::new(key, 0);
            let kind = if down {
                EventKind::NoteOn { note, velocity: Self::KEYBOARD_VELOCITY }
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

        // Mix down to what the host asked for: stereo, or mono.
        self.volume.set_target(settings.volume * Self::HEADROOM);
        match audio {
            [left, right, ..] => {
                let mixed = self.left.iter().zip(&self.right);
                for ((left, right), (voice_left, voice_right)) in
                    left.iter_mut().zip(right.iter_mut()).zip(mixed)
                {
                    let volume = self.volume.next();
                    *left = voice_left * volume;
                    *right = voice_right * volume;
                }
            }
            [mono] => {
                let mixed = self.left.iter().zip(&self.right);
                for (sample, (voice_left, voice_right)) in mono.iter_mut().zip(mixed) {
                    *sample = lerp(*voice_left, *voice_right, 0.5) * self.volume.next();
                }
            }
            [] => {}
        }
    }

    fn tail(&self) -> Tail {
        // After the last key is let go, the notes still ring out. A release counts as over
        // at a thousandth of the level; half as long again gets it below -80 dB.
        Tail::Samples((1.5 * self.release_ms * 0.001 * self.sample_rate) as u32 + 64)
    }
}
