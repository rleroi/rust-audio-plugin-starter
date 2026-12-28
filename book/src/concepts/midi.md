# Notes and MIDI

## Events

Notes reach the DSP as events in `ctx.events`, sorted by time. Each has an `offset`: the
sample of the current block at which it happens.

```rust
for event in ctx.events {
    match event.kind {
        EventKind::NoteOn { note, velocity } => { /* note.key, note.channel */ }
        EventKind::NoteOff { note, .. } => {}
        _ => {}
    }
}
```

`velocity` and all other values are from 0 to 1. `note.key` is the MIDI key number, 60 is
middle C; `note.frequency_hz()` gives its pitch.

There are more kinds: pitch bend, pressure, controllers, "all notes off", and expression
for a single note (tuning, pressure, brightness, volume, pan). `dsp_kit::events` lists
them all.

To receive anything, `lib.rs` must ask for it:

```rust
const MIDI_INPUT: MidiConfig = MidiConfig::Basic;     // notes
const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;   // also pitch wheel and controllers
```

## Start notes where they belong

A block can be 2048 samples long: 43 ms at 48 kHz. Starting all notes at the beginning of
the block makes the timing depend on the block size, and fast passages sound uneven.
Instead: render up to the next event, handle it, render on.

```rust
let mut position = 0;
for event in ctx.events {
    let offset = (event.offset as usize).min(frames);
    self.render(position, offset, settings);
    position = offset;
    self.handle(event.kind, event.offset, ctx.events_out);
}
self.render(position, frames, settings);
```

The instrument template comes with this loop.

## Voices

An instrument that plays several notes at once has *voices*: one copy of the sound
generator per note. `dsp_kit::voice::Voices` manages them:

- `start(note)` finds a free voice. If all are busy it takes one over ("steals" it): a
  released one if possible, else the oldest.
- `release(&note)` gives you the voices playing that note, to start their release.
- `free_finished(..)` frees the voices whose sound has died away.

All voices are created up front. Starting a note allocates nothing.

When a voice ends, tell the host with a `VoiceEnded` event in `ctx.events_out`. CLAP hosts
use it for per-voice modulation.

## MPE and per-note expression

With MPE controllers (and "note expression" in VST3 and CLAP hosts) each note can bend,
swell and brighten on its own. `examples/synth` handles both forms: per-channel pitch bend,
pressure and CC 74 (MPE), and per-note tuning, pressure and brightness events.

## Sending notes

A MIDI effect pushes events to `ctx.events_out`, each with its `offset`:

```rust
ctx.events_out.push(Event::new(offset, EventKind::NoteOn { note, velocity }));
```

and asks for an output in `lib.rs`: `const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;`.

The buffer has a fixed size and drops events when it is full, so it never allocates.

Two things to get right:

- **Every note-on needs its note-off**, also when settings change while a key is down,
  and when playback stops. The MIDI effect template shows the bookkeeping.
- **Where MIDI effects go differs per host.** See
  [DAWs and troubleshooting](../daws.md#midi-effects).

## An on-screen keyboard

`ui_kit::Keyboard` draws one. It is connected to the DSP with `dsp_kit::keys::HeldKeys`,
128 on/off switches that both threads may touch: the window sets them, the DSP reads what
changed. The instrument template has it wired up.

## Testing

`TestHost::with_events(..)` sends events to the DSP at exact sample positions, and
`output.events` holds what came out. `Conformance::instrument` and
`Conformance::midi_effect` check, among other things, that the timing does not depend on
the block size.
