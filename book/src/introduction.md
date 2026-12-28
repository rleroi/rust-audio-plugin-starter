# Introduction

<img src="images/synth.png" alt="Starter Synth, one of the example plugins" width="960">

This is the guide to the [Rust Audio Plugin Starter](https://github.com/rleroi/rust-audio-plugin-starter), a starter template for audio
plugins written in Rust. You clone it, run one command,
and have a plugin that loads in your DAW. From there you write the part that is yours, the
sound, and leave the rest as it is.

What you get:

- **VST3 and CLAP plugins, and a standalone app**, from the same code, on macOS (Apple
  silicon and Intel), Windows and Linux.
- **Eleven example plugins** that build on each other, from a one-knob gain to a polyphonic
  synthesizer with presets and MPE.
- **Building blocks**: filters, delay lines, oscillators, envelopes, LFOs, oversampling,
  voice handling (`dsp-kit`); knobs, meters, keyboards and displays for curves, spectra and
  waveforms (`ui-kit`).
- **Tests that need no DAW**: every plugin is checked for the mistakes that cause clicks,
  crashes and broken projects.
- **Tooling**: one command to run a plugin while you work on it, one to put it in your DAW,
  one to check it the way a DAW would, one to build installers.

## Who it is for

You know some Rust, and the basics of audio: what a sample, a sample rate, a decibel and
an LFO are. You do not need to know how plugins work: the template takes care of that,
and this book explains it as it comes up.

## What it does not do

- **Audio Units (Logic Pro, GarageBand).** Not in this version. See
  [The framework underneath](framework.md#audio-units-later) for the way there.
- **AAX (Pro Tools).** Needs an agreement with Avid.

## How to read this book

Do the [quick start](quick-start.md), read [How a plugin gets its audio](basics.md) (short, and the
rest of the book builds on it), then do the [tutorial](tutorial.md). After that the
chapters under "How it works" are there for when you need them, and the
[example plugins](examples.md) show each idea in working code.
