# Tempo, latency and tails

## The transport

`ctx.transport` tells you where the song is:

| Field | Meaning |
|---|---|
| `playing` | Is the song running? |
| `tempo_bpm` | Beats per minute |
| `position_beats` | Where the block starts, in quarter notes from the start of the song |
| `time_signature` | For example `(4, 4)` |
| `bar_start_beats` | Where the current bar started |
| `loop_range_beats` | The loop, if one is set |

Most are an `Option`: not every host tells everything, and the standalone app has no song.
Have an answer for `None`. `tempo_bpm_or_default()` gives 120.

### Tempo sync

A rate "in eighth notes" is a `NoteValue`; `note_length_param` makes the parameter. Two
ways to follow the song:

- **Speed only**: compute the rate from the tempo. Simple, but the LFO starts wherever it
  happens to be.
- **Position too**: derive the phase from `position_beats`. Then the movement lines up
  with the bars, also when playback starts in the middle of the song, and when the song
  loops. `Lfo::sync` does this; see `examples/tremolo`. The arpeggiator does the same for
  its steps.

When the song is not playing, keep running at the tempo, so the user hears something
while trying things out.

## Latency

Some effects can only answer late: lookahead needs to see the future, and the filters of
oversampling take a few samples. The plugin then says how late it is, and the host shifts
everything else so that it lines up again:

```rust
fn latency_samples(&self) -> u32 {
    self.lookahead_samples
}
```

Rules:

- **Report the true number.** `conformance()` measures the delay of your DSP and compares.
- **Keep it constant.** Changing the latency while playing makes hosts stop, recompute
  and click. Decide it in `prepare`, and do not let it depend on a parameter the user
  turns while playing. If a setting needs less delay than the maximum, delay the rest
  anyway. `examples/saturator` (oversampling) and `examples/compressor` (lookahead) do.
- **Delay the dry signal as well.** A dry/wet mix of a late wet signal with an on-time
  dry signal sounds like a comb filter. `dsp_kit::mix::DryWet` keeps a delayed copy of
  the dry signal for this.
- **Bypass keeps the latency.** The bypassed signal must be late by the same amount, or
  switching bypass makes a jump. The template's bypass does this for you.

## Tails

What the plugin still puts out after its input has gone silent:

```rust
fn tail(&self) -> Tail {
    Tail::Samples(self.longest_echo_samples)
}
```

| | For |
|---|---|
| `Tail::None` | Silence in, silence out: gain, EQ, distortion |
| `Tail::Samples(n)` | Rings on for a while: delay, reverb, an instrument's release |
| `Tail::Infinite` | May never stop: feedback at 100 % |

Hosts use it to know when they can stop calling the plugin to save CPU, and how much to
add at the end when exporting a song. Too short and echoes are cut off.

## Sample-accurate automation

The host may change a parameter in the middle of a block. The template asks the host for
this (`SAMPLE_ACCURATE_AUTOMATION` in `lib.rs`), and the framework then calls `process`
with shorter blocks, each with its own settings. You do not have to do anything, as long as
your DSP does not depend on the block size.
