# Architecture

Every plugin in this template is made of the same four files, and one rule about which
may know about which.

```text
editor.rs ──► params.rs ◄── lib.rs ──► dsp.rs ──► dsp-kit
    │                          │
    └──► ui-kit                └──► plugin-kit ──► the plugin framework
```

An arrow means "uses". Read it as: the DSP knows about nothing but `dsp-kit`.

| File | What it is | May use |
|---|---|---|
| `dsp.rs` | The sound. Implements `dsp_kit::Processor`. | `dsp-kit`, plain Rust |
| `params.rs` | The parameters, and `settings()` which turns them into plain numbers for the DSP. | the framework, `dsp.rs` |
| `editor.rs` | The window. | `ui-kit`, `plugin-kit`, `params.rs` |
| `lib.rs` | The shell: presents the other three to the host. | everything |

And four shared crates:

| Crate | What it is | Knows the framework? |
|---|---|---|
| `dsp-kit` | DSP building blocks | no |
| `ui-kit` | Widgets, drawn with egui | no |
| `test-kit` | Runs DSP without a host, and checks it | no |
| `plugin-kit` | The glue between all of the above and the framework | **yes, the only one** |

## Why the DSP is kept apart

**You can test it.** `tests/dsp.rs` creates your processor, feeds it samples and looks at
what comes out. No DAW, no window, done in milliseconds. This is what makes the
[conformance checks](../testing.md) possible.

**You can reason about it.** A `process` function that only sees numbers has nothing to
get wrong but the numbers.

**It survives.** Plugin frameworks in Rust are young, and the one underneath this template
may have to be replaced one day ([The framework underneath](../framework.md)). If that
happens, `lib.rs` and `params.rs` are rewritten, about 150 lines per plugin. The DSP, its
tests and the widgets do not change.

## The one seam: `Processor`

```rust
pub trait Processor {
    /// The parameter values for one block, as plain numbers.
    type Settings;

    /// The sample rate is known. Allocate here.
    fn prepare(&mut self, spec: ProcessSpec);

    /// Playback starts over. Clear what you remember.
    fn reset(&mut self);

    /// One block of audio, changed in place.
    fn process(&mut self, audio: &mut [&mut [f32]], ctx: &mut ProcessContext<'_>, settings: &Self::Settings);

    fn latency_samples(&self) -> u32 { 0 }
    fn tail(&self) -> Tail { Tail::None }
}
```

A block is the chunk of audio the host hands over at once ([How a plugin gets its audio](../basics.md#blocks)). `ProcessContext` carries what a block comes with besides audio: the transport (tempo,
song position), the events (notes) coming in, a place to put events going out, and the
sidechain input.

Everything hangs on this trait: the plugin shell, the test host, the benchmarks, the
conformance checks. Implement it, and all of them work with your DSP.

## How a block of audio travels

1. The host calls `process` in `lib.rs`.
2. `lib.rs` asks `params.settings()` for the current values, as a `Settings`.
3. `plugin_kit::Engine` hands your processor the audio, the events and the transport,
   handles bypass, and measures the output level for the meter.
4. Your `dsp.rs` changes the samples.

## How the rule is kept

Partly by construction: `dsp-kit` does not depend on the framework, so DSP code in it
cannot use it. For the `dsp.rs` of each plugin there is a check:

```sh
cargo xtask lint-arch
```

It fails when a `src/dsp*` file mentions the framework, `plugin-kit` or `egui`. It runs as
part of `cargo xtask ci`.

## Conventions

- **Parameters are in the units people think in** (dB, Hz, ms, %). `settings()` converts
  to what the DSP wants (gain factors, fractions).
- **Smoothing is done in the DSP**, with `dsp_kit::Smoother`, not by the framework. So
  the DSP behaves the same in a test as in a DAW.
- **The DSP hands out handles** for what the window wants to show (`Meter`, `Readout`,
  `Scope`): see [From the audio thread to the window](audio-to-gui.md).
- **No `unsafe`.** The workspace forbids it. You do not need it.
