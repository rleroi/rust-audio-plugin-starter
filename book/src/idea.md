# From idea to plugin

A plugin idea becomes code more easily once you have answered a few questions. Ten
minutes with this page saves hours later.

## The questions

**What goes in and what comes out?**

| It is | In | Out | Start from |
|---|---|---|---|
| An effect | audio | audio | `cargo xtask new name` |
| An instrument | notes | audio | `--kind instrument` |
| A MIDI effect | notes | notes | `--kind midi-effect` |

Does it need a second input (a sidechain)? See
[Inputs, outputs and sidechain](concepts/buses.md).

**What can the user change?** List the parameters. For each: a name, a unit (dB, Hz, ms,
%), a range, a default. Fewer is better: every knob is a decision you hand to the user.

**What must it remember between samples?** Nothing (gain, distortion)? The recent past
(delay, reverb, filters)? Notes that are held (instruments)? This is the state in your
`dsp.rs` struct, and what `reset` must clear.

**Does it delay the signal?** Lookahead and oversampling do. Then the host must be told:
[Tempo, latency and tails](concepts/timing.md).

**Does it ring on after the input stops?** Delays and reverbs do. Same chapter.

**Does it follow the song?** Tempo-synced rates, things that happen on the beat.

**What should the window show?** Besides the knobs: is there something to *see*? A curve,
a meter, a waveform? [The window](concepts/gui.md) lists what is there.

## Find the nearest example

| Your idea is like | Look at |
|---|---|
| Changing level, panning, mixing | `gain` |
| Anything moved by an LFO: tremolo, auto-pan, vibrato, chorus | `tremolo` |
| Echo, chorus, flanger, comb filter, reverb | `delay` |
| Distortion, saturation, bit crushing, waveshaping | `saturator` |
| EQ, filter, tone control | `eq` |
| Mastering EQ, crossover, anything that must not shift phase | `linear-eq` |
| Compressor, gate, limiter, ducker, anything that reacts to level | `compressor` |
| Meter, tuner, visualizer | `analyzer` |
| Synthesizer | `synth` |
| Arpeggiator, chord maker, note transformer | `arp` |
| Sample player, drum machine, looper | `sampler` |

## Then

1. Write `Settings` and `process` in `dsp.rs`. Listen with `cargo xtask dev`.
2. Write a test for the one thing that must be true about the sound.
3. Add the parameters and the controls.
4. Try it in your DAW: `cargo xtask install`, then `cargo xtask validate`.

Get it to make sound first. Make it good second. Make it pretty last.
