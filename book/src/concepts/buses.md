# Inputs, outputs and sidechain

## Layouts

`lib.rs` tells the host which inputs and outputs the plugin has. `plugin_kit::layouts`
has the usual ones:

| Layout | In | Out |
|---|---|---|
| `layouts::EFFECT` | stereo or mono | the same |
| `layouts::EFFECT_WITH_SIDECHAIN` | stereo or mono, plus a sidechain | the same |
| `layouts::INSTRUMENT` | none | stereo or mono |
| `layouts::MIDI_EFFECT` | none | stereo, silent |

```rust
const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = layouts::EFFECT;
```

Each offers more than one arrangement, and the host picks. So your DSP must work with
one channel as well as with two: loop over `audio.iter_mut()` and never write `audio[1]`
without checking that it is there. `conformance()` runs your DSP in mono and stereo.

`spec.num_channels` in `prepare` tells you how many channels there will be.

## Sidechain

A sidechain is a second input that the plugin listens to but does not pass on: the kick
drum that makes a compressor duck the bass.

1. In `lib.rs`: `layouts::EFFECT_WITH_SIDECHAIN`.
2. In `dsp.rs`: read it from `ctx.sidechain`.

```rust
if !ctx.sidechain.is_empty() {
    if let Some(samples) = ctx.sidechain.channel(0) {
        // the same number of samples as the main input
    }
}
```

Be ready for three situations:

- **Nothing is connected.** Most hosts then send silence. Give the user a switch between
  "listen to the input" and "listen to the sidechain", as `examples/compressor` does. A
  compressor that listens to a silent sidechain does nothing, and the user wonders why.
- **The host has no sidechain at all.** `ctx.sidechain.is_empty()` is true. Fall back to
  the main input.
- **The sidechain has fewer channels than the main input.** Mono into a stereo
  compressor is common.

In a test: `TestHost::with_sidechain(..)`.

How to route a signal into a sidechain differs per host:
[DAWs and troubleshooting](../daws.md#sidechain).

## Other layouts

Surround, several outputs (a drum machine with one output per drum) and the like are
possible with the framework's `AudioIOLayout`, written out in `lib.rs`. The `Processor`
trait in this template sees one main bus and one sidechain; more than that needs an
extension of `plugin_kit::Engine`.
