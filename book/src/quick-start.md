# Quick start

Five minutes from nothing to a plugin in your DAW.

## 1. Install Rust

Get it from [rustup.rs](https://rustup.rs). The right version of Rust is picked
automatically (`rust-toolchain.toml` names it).

You also need the usual build tools of your system:

- **macOS**: `xcode-select --install`
- **Windows**: the "Desktop development with C++" part of the Visual Studio Build Tools
  (the Rust installer offers it)
- **Linux**: a C compiler and a handful of libraries. `cargo xtask doctor` tells you the
  exact command.

## 2. Get the template

On [GitHub](https://github.com/rleroi/rust-audio-plugin-starter), press "Use this template" to get a repository of your own, then clone
it. Or just clone the template itself:

```sh
git clone https://github.com/rleroi/rust-audio-plugin-starter.git
```

## 3. Check your computer

```sh
cargo xtask doctor
```

It lists what is there and what is missing, with the command that fixes it. The first run
takes a few minutes: it builds the tooling.

## 4. Hear something

```sh
cargo xtask dev gain
```

A window opens with the Gain example, and a drum loop plays through it. Turn the knob.
Now open `examples/gain/src/dsp.rs`, change something, save: the app restarts with your
change.

## 5. Put it in your DAW

```sh
cargo xtask install gain
```

This builds "Starter Gain" as a VST3 and a CLAP plugin and copies both to your personal
plugin folders. Rescan plugins in your DAW and look for "Starter Gain". If it is not there,
see [DAWs and troubleshooting](daws.md).

## 6. Start your own

```sh
cargo xtask new my-plugin
```

A plugin of your own now lives in `plugins/my-plugin`. Other starting points:

```sh
cargo xtask new my-synth --kind instrument
cargo xtask new my-arp   --kind midi-effect
```

Then:

```sh
cargo xtask dev my-plugin        # run it, restarting whenever you save
cargo test -p my-plugin          # check it
cargo xtask install my-plugin    # put it in your DAW
```

Before you give a plugin to anyone else, put your name in `vendor.toml`.

Next: [How a plugin gets its audio](basics.md), then [build a tremolo step by step](tutorial.md).
