# How a plugin gets its audio

You know what a sample, a sample rate and a decibel are. This page is about what is
particular to plugins: audio arrives in **blocks**, and most rules in this book follow
from that.

## Channels and frames

The audio comes as one slice of `f32` samples per channel. A **frame** is one moment in
time across all channels: one sample for the left and one for the right.

```text
             frame 0   frame 1   frame 2   frame 3
left    [     0.00,     0.12,     0.23,     0.31,  ... ]
right   [     0.00,     0.10,     0.19,     0.27,  ... ]
```

In code this is `audio[channel][frame]`: one slice per channel, and a frame is a column
through them. (Not `L R L R ...` in one slice, as in a WAV file.)

Careful with the word "samples". A DAW that says "buffer size: 512 samples" means 512
frames: 512 moments in time. In stereo that is 1024 numbers, 512 in each channel. Counted
literally, samples and frames are only the same in mono. This book follows the habit and
says "samples" for lengths of time (a latency of 3072 samples, a block of 512 samples):
read it as "per channel".

## Blocks

A plugin does not get its audio one sample at a time, and not as a whole song either. The
host (the DAW) hands it a **block**: the next few hundred frames. Another word for it is
**buffer**.

```text
time ──►
┌──────────────┬──────────────┬──────────────┬──────────────┐
│ 512 frames   │ 512 frames   │ 512 frames   │ 512 frames   │  ...
└──────────────┴──────────────┴──────────────┴──────────────┘
   process()      process()      process()      process()
```

For every block the host calls your `process` function once. You change the samples in
place and return.

How long a block is, is the buffer size in the audio settings of the DAW:

| Block | Lasts, at 48 kHz |
|---|---|
| 64 frames | 1.3 ms |
| 512 frames | 10.7 ms |
| 2048 frames | 42.7 ms |

## What follows from blocks

**1. You do not choose the size.** The host does, and it may send a different size every
time, down to a single frame: it cuts blocks at loop points and where automation changes.
So the result must never depend on where the blocks happen to be cut. 512 frames in one
go must sound the same as 512 blocks of one frame. Every plugin in this template is
tested for that.

**2. The next block is always due.** If `process` takes too long, the sound has a gap,
heard as a click. That is why `process` must not do anything that *can* take long, like
asking for memory or taking a lock
([The rules of the audio thread](concepts/realtime.md)).

**3. The sound does not stop at the end of a block.** Whatever must carry over lives in
the struct of your DSP, not in local variables of `process`: the phase of an oscillator,
the last second of sound for an echo.

**4. Parameters arrive once per block.** A knob that is being turned gives a new value
with each block: a staircase. Multiplied with the signal, every step is a small click.
So such values glide to their target per sample, with a `Smoother`. You will see one in
almost every plugin here.

**5. The sample rate is not yours either.** It is told in `prepare`, before the first
block. Anything in samples (a delay time, a filter coefficient) is computed from it
there, never hard-coded.

## What a plugin is, then

A struct, and a function that the host calls for one block after another:

```rust
fn process(&mut self, audio: &mut [&mut [f32]], /* ... */) {
    for channel in audio.iter_mut() {       // left, right
        for sample in channel.iter_mut() {  // one frame after another
            *sample *= 0.5;                 // quieter by 6 dB
        }
    }
}
```

That is a working effect.

## Units

Knobs are in the units people think in: dB, Hz, ms, %. The DSP gets what it computes
with: gain factors, fractions. The conversion (`db_to_gain` and the like) happens in
between, in `params.rs`.

Words you do not know are in the [glossary](glossary.md).

Next: [build a tremolo step by step](tutorial.md).
