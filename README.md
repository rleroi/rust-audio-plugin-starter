# Rust Audio Plugin Starter

**[Read the guide](https://rleroi.github.io/rust-audio-plugin-starter/)**

A starter template for audio plugins in Rust. Clone it, run one command, and you have a
plugin that loads in your DAW. Then write the part that is yours: the sound.

<img src="book/src/images/synth.png" alt="Starter Synth, one of the example plugins" width="820">

- **VST3, CLAP and a standalone app** from one codebase, in pure Rust
- **macOS** (Apple silicon and Intel), **Windows** and **Linux**
- Works in Ableton Live, FL Studio, Bitwig, Reaper and every other VST3 or CLAP host
- **Eleven example plugins**, from a one-knob gain to a polyphonic MPE synthesizer
- A **GUI kit**: knobs, meters, keyboards, displays for envelopes, spectra and waveforms
- A **DSP kit**: filters, delays, oscillators, envelopes, LFOs, oversampling, voices
- **Tests without a DAW**, and checks for the mistakes that cause clicks and crashes
- **CI and installers**: GitHub Actions for all three systems, releases from a tag

## Quick start

You need [Rust](https://rustup.rs) and your system's build tools.

```sh
cargo xtask doctor               # is this computer ready?
cargo xtask dev gain             # hear the Gain example, as an app
cargo xtask install gain         # put it in your DAW

cargo xtask new my-plugin        # start your own
cargo xtask dev my-plugin        # ... and work on it: restarts when you save
```

Other starting points: `--kind instrument`, `--kind midi-effect`.

## Where things are

```text
plugins/       your plugins: `cargo xtask new` puts them here
examples/      eleven reference plugins, safe to delete
templates/     what `cargo xtask new` copies
crates/
  dsp-kit/     DSP building blocks (plain Rust)
  ui-kit/      widgets (egui)
  plugin-kit/  the glue to the plugin framework
  test-kit/    run and check DSP without a DAW
xtask/         the `cargo xtask` commands
book/          the guide
vendor.toml    your name, shown in every DAW: edit this once
```

Each plugin is four files:

| File | What it is |
|---|---|
| `dsp.rs` | The sound. Plain Rust, tested without a DAW. **You work here.** |
| `params.rs` | What the user and the host can change. |
| `editor.rs` | The window. |
| `lib.rs` | Presents the three to the host. Rarely changes. |

## The examples

| | Shows |
|---|---|
| `gain` | The anatomy of a plugin |
| `tremolo` | LFO, tempo sync, choice parameters |
| `delay` | Delay lines, feedback, tails |
| `saturator` | Oversampling, latency |
| `eq` | Filters, a draggable response curve |
| `linear-eq` | Linear phase: FFT filtering, reporting latency |
| `compressor` | Sidechain input, lookahead, gain-reduction meter |
| `analyzer` | Getting audio to the window, FFT |
| `synth` | Polyphony, MPE, presets, on-screen keyboard |
| `arp` | MIDI in, MIDI out, in time with the song |
| `sampler` | Loading files in the background |

<p>
<img src="book/src/images/eq.png" alt="Starter EQ" width="400">
<img src="book/src/images/compressor.png" alt="Starter Compressor" width="400">
<img src="book/src/images/analyzer.png" alt="Starter Analyzer" width="400">
<img src="book/src/images/sampler.png" alt="Starter Sampler" width="400">
</p>

The widgets they are made of (`ui-kit`), in both themes:

<p>
<img src="book/src/images/widgets-graphite.png" alt="All widgets, dark theme" width="400">
<img src="book/src/images/widgets-aluminium.png" alt="All widgets, light theme" width="400">
</p>

## The guide

**[The guide](https://rleroi.github.io/rust-audio-plugin-starter/)** explains everything,
starting with a tutorial that builds a tremolo.

Its sources are in `book/src`. To read your own copy as a website:

```sh
cargo install mdbook
mdbook serve book --open
```

## Commands

```text
cargo xtask new <name>        start a plugin
cargo xtask dev <plugin>      run as an app, restart on save
cargo xtask install <plugin>  build and copy to your plugin folders
cargo xtask validate <plugin> check it the way a DAW would
cargo xtask ci                every check the CI server runs
cargo xtask package <plugin>  build installers
cargo xtask --help            all of them
```

## Not included

Audio Units (Logic Pro) and AAX (Pro Tools). The guide explains the way to Audio Units.

## Built on

[nice-plug](https://codeberg.org/nice-plug/nice-plug) (the plugin formats) and
[egui](https://github.com/emilk/egui) (the windows). The framework is pinned and kept at
arm's length: see "The framework underneath" in the guide.

## Licence

MIT or Apache 2.0, at your choice. Plugins you make with it are yours, closed or open.

"VST" is a trademark of Steinberg Media Technologies GmbH.
