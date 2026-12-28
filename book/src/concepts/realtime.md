# The rules of the audio thread

The host calls your `process` function hundreds of times per second, once for every
[block](../basics.md#blocks) of audio, on a thread that has one job: deliver the next
block in time. At 48 kHz with 64-sample blocks there
are 1.3 milliseconds per block, for all plugins in the project together. When a plugin is
late, the listener hears a click or a dropout.

So the question for every line in `process` is not "is it fast?" but "can it ever take
long?".

## The rules

In `process` and everything it calls:

1. **Do not allocate memory.** No `Vec::push` beyond the capacity, no `Vec::new` with
   contents, `Box::new`, `String`, `format!`, `collect()`, `clone()` of anything that owns
   memory. The allocator can take a lock or ask the operating system, and either can take
   long.
2. **Do not lock.** No `Mutex`, no `RwLock`. The thread that holds the lock may be asleep.
3. **Do not wait for anything else**: files, network, printing, sleeping.
4. **Do not panic.** A panic on the audio thread takes the DAW down with it, and the
   user's unsaved work. No `unwrap`, no `expect`, no `[index]` that could be out of range
   with unusual input.

And one about the sound:

5. **Do not let values jump.** A parameter that changes from one block to the next must
   glide (`Smoother`), or it clicks.

## What to do instead

| Instead of | Do |
|---|---|
| Allocating in `process` | Allocate in `prepare`, for the largest block (`spec.max_block_size`) |
| A `Mutex` between window and audio | Atomics and lock-free handles: [From the audio thread to the window](audio-to-gui.md) |
| Reading a file | Do it on a background thread, hand the result over: see `examples/sampler` |
| `unwrap()` | `if let`, `.get()`, `.unwrap_or(default)` |
| Dropping a large buffer | Hand it back to the thread it came from (`dsp_kit::handoff` does this) |

## Things that go wrong quietly

**Denormals.** Numbers very close to zero (below about 1e-38) are up to a hundred times
slower to compute with on some processors. They appear where a signal fades out forever:
in feedback loops and filters. The building blocks in `dsp-kit` take care of their own;
if you write a feedback loop, flush tiny values to zero (`dsp_kit::math::flush_denormal`).

**NaN and infinity.** One division by zero, and a filter or delay line stays broken until
the plugin is reloaded. Guard divisions and logarithms.

**Block sizes.** Hosts send blocks of any size, including 1 sample, and change the size
whenever they like. Never assume a size; the result must not depend on it.

**Sample rates.** Anything in "samples" means something else at 96 kHz. Compute times and
frequencies from `spec.sample_rate` in `prepare`.

## How the template helps

- **`conformance()`** in every plugin's tests runs the DSP with many block sizes and
  inputs and reports allocations, NaNs, denormals, and output that depends on the block
  size. See [Testing](../testing.md).
- **Debug builds stop with a message when `process` allocates**, also inside the DAW.
- **The lints** warn about `unwrap`, `expect` and `panic!` everywhere.
- **`cargo xtask validate`** runs pluginval and clap-validator, which try to break the
  plugin the way hosts do.

## Outside `process`

`prepare`, the constructor (`Default`), the window and background tasks are not on the
audio thread. Allocate, lock and read files there as you like.
