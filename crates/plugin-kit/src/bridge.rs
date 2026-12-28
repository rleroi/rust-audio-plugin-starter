//! Translating between the framework's types and the plain ones of `dsp-kit`.
//!
//! This is the seam that keeps your DSP independent of the plugin framework: everything the
//! host says passes through here and comes out as `dsp_kit` types, and the other way round.

use dsp_kit::{Event, EventKind, Note, Tail, Transport};
use nice_plug::midi::{Channel, Key, VoiceID};
use nice_plug::prelude::{NoteEvent, ProcessStatus, Transport as HostTransport};

/// MIDI controller numbers with a meaning of their own.
const CC_ALL_SOUND_OFF: u8 = 120;
const CC_ALL_NOTES_OFF: u8 = 123;

/// The host's clock in `dsp-kit` terms.
pub(crate) fn transport(host: &HostTransport) -> Transport {
    let time_signature = match (host.time_sig_numerator, host.time_sig_denominator) {
        (Some(numerator), Some(denominator)) => {
            u32::try_from(numerator).ok().zip(u32::try_from(denominator).ok())
        }
        _ => None,
    };
    Transport {
        playing: host.playing,
        recording: host.recording,
        tempo_bpm: host.tempo,
        time_signature,
        position_beats: host.pos_beats(),
        position_samples: host.pos_samples(),
        bar_start_beats: host.bar_start_pos_beats(),
        loop_range_beats: host.loop_range_beats(),
    }
}

/// What the host should do after this block, given how long the processor rings out.
pub(crate) fn status(tail: Tail) -> ProcessStatus {
    match tail {
        Tail::None => ProcessStatus::Normal,
        Tail::Samples(samples) => ProcessStatus::Tail(samples),
        Tail::Infinite => ProcessStatus::KeepAlive,
    }
}

/// Which notes an event from the host is meant for.
///
/// Hosts may leave parts of the address open ("this key on any channel", "every note").
enum Target {
    One(Note),
    KeyOnEveryChannel(u8),
    Everything,
}

fn target(key: Key, channel: Channel, voice_id: VoiceID) -> Target {
    match (voice_id.id(), key.number(), channel.number()) {
        // With an id, the id alone says which note is meant (see `Note::matches`), so key and
        // channel may be left open.
        (Some(id), key, channel) => Target::One(Note {
            key: key.unwrap_or(0),
            channel: channel.unwrap_or(0),
            voice_id: Some(id),
        }),
        (None, Some(key), Some(channel)) => Target::One(Note::new(key, channel)),
        (None, Some(key), None) => Target::KeyOnEveryChannel(key),
        (None, None, _) => Target::Everything,
    }
}

/// Translate one event from the host. Most events become exactly one `dsp-kit` event; a few
/// become several or none, which is why this takes a function instead of returning a value.
pub(crate) fn incoming<S>(event: &NoteEvent<S>, mut push: impl FnMut(Event)) {
    let offset = event.timing();
    let mut emit = |kind: EventKind| push(Event::new(offset, kind));

    // An expression event only makes sense for one particular note.
    let one = |key: Key, channel: Channel, voice_id: VoiceID| match target(key, channel, voice_id) {
        Target::One(note) => Some(note),
        _ => None,
    };

    match *event {
        NoteEvent::NoteOn { voice_id, channel, key, velocity, .. } => {
            // A note-on has to say which key: there is nothing to play otherwise.
            if let (Some(key), Some(channel)) = (key.number(), channel.number()) {
                let note = Note { key, channel, voice_id: voice_id.id() };
                emit(EventKind::NoteOn { note, velocity });
            }
        }
        NoteEvent::NoteOff { voice_id, channel, key, velocity, .. } => {
            match target(key, channel, voice_id) {
                Target::One(note) => emit(EventKind::NoteOff { note, velocity }),
                Target::KeyOnEveryChannel(key) => {
                    for channel in 0..16 {
                        emit(EventKind::NoteOff { note: Note::new(key, channel), velocity });
                    }
                }
                Target::Everything => emit(EventKind::AllNotesOff),
            }
        }
        NoteEvent::Choke { voice_id, channel, key, .. } => match target(key, channel, voice_id) {
            Target::One(note) => emit(EventKind::Choke { note }),
            Target::KeyOnEveryChannel(key) => {
                for channel in 0..16 {
                    emit(EventKind::Choke { note: Note::new(key, channel) });
                }
            }
            Target::Everything => emit(EventKind::AllSoundOff),
        },

        NoteEvent::PolyPressure { voice_id, channel, key, pressure, .. } => {
            if let Some(note) = one(key, channel, voice_id) {
                emit(EventKind::Pressure { note, value: pressure });
            }
        }
        NoteEvent::PolyTuning { voice_id, channel, key, tuning, .. } => {
            if let Some(note) = one(key, channel, voice_id) {
                emit(EventKind::Tuning { note, semitones: tuning });
            }
        }
        NoteEvent::PolyBrightness { voice_id, channel, key, brightness, .. } => {
            if let Some(note) = one(key, channel, voice_id) {
                emit(EventKind::Brightness { note, value: brightness });
            }
        }
        NoteEvent::PolyVolume { voice_id, channel, key, gain, .. } => {
            if let Some(note) = one(key, channel, voice_id) {
                emit(EventKind::Volume { note, gain });
            }
        }
        NoteEvent::PolyPan { voice_id, channel, key, pan, .. } => {
            if let Some(note) = one(key, channel, voice_id) {
                emit(EventKind::Pan { note, pan });
            }
        }

        NoteEvent::PolyModulation { voice_id, poly_modulation_id, normalized_offset, .. } => {
            emit(EventKind::VoiceModulation {
                voice_id,
                param: poly_modulation_id,
                normalized_offset,
            });
        }
        NoteEvent::MonoAutomation { poly_modulation_id, normalized_value, .. } => {
            emit(EventKind::ParamBaseChanged { param: poly_modulation_id, normalized_value });
        }

        NoteEvent::MidiChannelPressure { channel, pressure, .. } => {
            emit(EventKind::ChannelPressure { channel, value: pressure });
        }
        // The host sends 0..1 with 0.5 in the middle. We use -1..1.
        NoteEvent::MidiPitchBend { channel, value, .. } => {
            emit(EventKind::PitchBend { channel, value: value * 2.0 - 1.0 });
        }
        NoteEvent::MidiCC { cc: CC_ALL_NOTES_OFF, .. } => emit(EventKind::AllNotesOff),
        NoteEvent::MidiCC { cc: CC_ALL_SOUND_OFF, .. } => emit(EventKind::AllSoundOff),
        NoteEvent::MidiCC { channel, cc, value, .. } => {
            emit(EventKind::ControlChange { channel, controller: cc, value });
        }
        NoteEvent::MidiProgramChange { channel, program, .. } => {
            emit(EventKind::ProgramChange { channel, program });
        }

        // Not translated: vibrato and expression per note (rarely sent), system exclusive
        // messages, and events that only ever go from plugin to host.
        _ => {}
    }
}

/// Translate one event from the processor for the host.
pub(crate) fn outgoing<S>(event: &Event, mut send: impl FnMut(NoteEvent<S>)) {
    let timing = event.offset;
    let address = |note: Note| {
        (
            note.voice_id.map_or(VoiceID::Wildcard, VoiceID::ID),
            Channel::Number(note.channel),
            Key::Number(note.key),
        )
    };

    match event.kind {
        EventKind::NoteOn { note, velocity } => {
            let (voice_id, channel, key) = address(note);
            send(NoteEvent::NoteOn { timing, voice_id, channel, key, velocity });
        }
        EventKind::NoteOff { note, velocity } => {
            let (voice_id, channel, key) = address(note);
            send(NoteEvent::NoteOff { timing, voice_id, channel, key, velocity });
        }
        EventKind::Choke { note } => {
            let (voice_id, channel, key) = address(note);
            send(NoteEvent::Choke { timing, voice_id, channel, key });
        }
        EventKind::VoiceEnded { note } => {
            let (voice_id, channel, key) = address(note);
            send(NoteEvent::VoiceTerminated { timing, voice_id, channel, key });
        }
        EventKind::AllNotesOff | EventKind::AllSoundOff => {
            let cc = if event.kind == EventKind::AllNotesOff {
                CC_ALL_NOTES_OFF
            } else {
                CC_ALL_SOUND_OFF
            };
            for channel in 0..16 {
                send(NoteEvent::MidiCC { timing, channel, cc, value: 0.0 });
            }
        }

        EventKind::Pressure { note, value } => {
            let (voice_id, channel, key) = address(note);
            send(NoteEvent::PolyPressure { timing, voice_id, channel, key, pressure: value });
        }
        EventKind::Tuning { note, semitones } => {
            let (voice_id, channel, key) = address(note);
            send(NoteEvent::PolyTuning { timing, voice_id, channel, key, tuning: semitones });
        }
        EventKind::Brightness { note, value } => {
            let (voice_id, channel, key) = address(note);
            send(NoteEvent::PolyBrightness { timing, voice_id, channel, key, brightness: value });
        }
        EventKind::Volume { note, gain } => {
            let (voice_id, channel, key) = address(note);
            send(NoteEvent::PolyVolume { timing, voice_id, channel, key, gain });
        }
        EventKind::Pan { note, pan } => {
            let (voice_id, channel, key) = address(note);
            send(NoteEvent::PolyPan { timing, voice_id, channel, key, pan });
        }

        EventKind::PitchBend { channel, value } => {
            let value = (value.clamp(-1.0, 1.0) + 1.0) / 2.0;
            send(NoteEvent::MidiPitchBend { timing, channel, value });
        }
        EventKind::ChannelPressure { channel, value } => {
            send(NoteEvent::MidiChannelPressure { timing, channel, pressure: value });
        }
        EventKind::ControlChange { channel, controller, value } => {
            send(NoteEvent::MidiCC { timing, channel, cc: controller, value });
        }
        EventKind::ProgramChange { channel, program } => {
            send(NoteEvent::MidiProgramChange { timing, channel, program });
        }

        // Modulation events only ever travel from host to plugin.
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type HostEvent = NoteEvent<()>;

    fn translate(event: HostEvent) -> Vec<Event> {
        let mut events = Vec::new();
        incoming(&event, |event| events.push(event));
        events
    }

    fn back(event: Event) -> Vec<HostEvent> {
        let mut events = Vec::new();
        outgoing(&event, |event| events.push(event));
        events
    }

    #[test]
    fn notes_keep_their_key_channel_id_and_moment() {
        let on = HostEvent::NoteOn {
            timing: 7,
            voice_id: VoiceID::ID(42),
            channel: Channel::Number(3),
            key: Key::Number(60),
            velocity: 0.8,
        };
        let expected = Event::new(
            7,
            EventKind::NoteOn { note: Note::new(60, 3).with_voice_id(42), velocity: 0.8 },
        );
        assert_eq!(translate(on), [expected]);
        assert_eq!(back(expected), [on], "and the same on the way out");

        let anonymous = HostEvent::NoteOff {
            timing: 9,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Number(0),
            key: Key::Number(60),
            velocity: 0.0,
        };
        assert_eq!(translate(anonymous), [Event::note_off(9, 60)]);
    }

    #[test]
    fn open_addresses_reach_every_note_they_could_mean() {
        let off = |key, channel, voice_id| HostEvent::NoteOff {
            timing: 0,
            voice_id,
            channel,
            key,
            velocity: 0.0,
        };

        // An id is enough, whatever key and channel say.
        let by_id = translate(off(Key::Wildcard, Channel::Wildcard, VoiceID::ID(5)));
        let [Event { kind: EventKind::NoteOff { note, .. }, .. }] = by_id[..] else {
            panic!("expected one note-off, got {by_id:?}");
        };
        assert!(note.matches(&Note::new(72, 9).with_voice_id(5)));

        // A key on any channel: one note-off per channel.
        let any_channel = translate(off(Key::Number(60), Channel::Wildcard, VoiceID::Wildcard));
        assert_eq!(any_channel.len(), 16);
        assert!(any_channel.contains(&Event::new(
            0,
            EventKind::NoteOff { note: Note::new(60, 11), velocity: 0.0 }
        )));

        // Everything.
        let everything = translate(off(Key::Wildcard, Channel::Wildcard, VoiceID::Wildcard));
        assert_eq!(everything, [Event::new(0, EventKind::AllNotesOff)]);

        let choke_all = HostEvent::Choke {
            timing: 0,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Wildcard,
            key: Key::Wildcard,
        };
        assert_eq!(translate(choke_all), [Event::new(0, EventKind::AllSoundOff)]);
    }

    #[test]
    fn a_note_on_without_a_key_is_dropped() {
        let nonsense = HostEvent::NoteOn {
            timing: 0,
            voice_id: VoiceID::ID(1),
            channel: Channel::Number(0),
            key: Key::Wildcard,
            velocity: 1.0,
        };
        assert!(translate(nonsense).is_empty());
    }

    #[test]
    fn pitch_bend_is_centred_on_zero() {
        let bend = |value| HostEvent::MidiPitchBend { timing: 0, channel: 1, value };
        let kind = |value| EventKind::PitchBend { channel: 1, value };
        assert_eq!(translate(bend(0.5)), [Event::new(0, kind(0.0))]);
        assert_eq!(translate(bend(1.0)), [Event::new(0, kind(1.0))]);
        assert_eq!(translate(bend(0.0)), [Event::new(0, kind(-1.0))]);
        assert_eq!(back(Event::new(0, kind(-1.0))), [bend(0.0)]);
    }

    #[test]
    fn the_all_notes_off_controllers_become_their_own_events() {
        let cc = |cc| HostEvent::MidiCC { timing: 3, channel: 0, cc, value: 0.0 };
        assert_eq!(translate(cc(123)), [Event::new(3, EventKind::AllNotesOff)]);
        assert_eq!(translate(cc(120)), [Event::new(3, EventKind::AllSoundOff)]);
        let mod_wheel = EventKind::ControlChange { channel: 0, controller: 1, value: 0.0 };
        assert_eq!(translate(cc(1)), [Event::new(3, mod_wheel)]);
        assert_eq!(back(Event::new(3, EventKind::AllSoundOff)).len(), 16, "one per channel");
    }

    #[test]
    fn expression_and_modulation_events() {
        let pressure = HostEvent::PolyPressure {
            timing: 1,
            voice_id: VoiceID::Wildcard,
            channel: Channel::Number(2),
            key: Key::Number(64),
            pressure: 0.4,
        };
        let expected = Event::new(1, EventKind::Pressure { note: Note::new(64, 2), value: 0.4 });
        assert_eq!(translate(pressure), [expected]);
        assert_eq!(back(expected), [pressure]);

        let modulation = HostEvent::PolyModulation {
            timing: 2,
            voice_id: 7,
            poly_modulation_id: 11,
            normalized_offset: -0.25,
        };
        let kind = EventKind::VoiceModulation { voice_id: 7, param: 11, normalized_offset: -0.25 };
        assert_eq!(translate(modulation), [Event::new(2, kind)]);
        assert!(back(Event::new(2, kind)).is_empty(), "modulation never goes back to the host");

        let ended =
            Event::new(5, EventKind::VoiceEnded { note: Note::new(60, 0).with_voice_id(3) });
        assert!(matches!(
            back(ended)[..],
            [HostEvent::VoiceTerminated { timing: 5, voice_id: VoiceID::ID(3), .. }]
        ));
    }

    #[test]
    fn the_clock_is_translated_field_by_field() {
        let mut host = HostTransport::new(48_000.0);
        host.playing = true;
        host.tempo = Some(128.0);
        host.time_sig_numerator = Some(3);
        host.time_sig_denominator = Some(4);
        host.pos_beats = Some(6.0);

        let ours = transport(&host);
        assert!(ours.playing);
        assert_eq!(ours.tempo_bpm, Some(128.0));
        assert_eq!(ours.time_signature, Some((3, 4)));
        assert_eq!(ours.position_beats, Some(6.0));
        assert_eq!(ours.bar_start_beats, Some(6.0), "worked out from position and signature");
        assert!(ours.position_samples.is_some(), "worked out from beats and tempo");

        assert_eq!(transport(&HostTransport::new(44_100.0)).tempo_bpm, None);
    }

    #[test]
    fn tails_tell_the_host_how_long_to_keep_calling() {
        assert_eq!(status(Tail::None), ProcessStatus::Normal);
        assert_eq!(status(Tail::Samples(480)), ProcessStatus::Tail(480));
        assert_eq!(status(Tail::Infinite), ProcessStatus::KeepAlive);
    }
}
