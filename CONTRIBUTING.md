# Contributing

## Before you send a change

```sh
cargo xtask ci
```

runs what the CI server runs: formatting, lints, tests, documentation, the architecture
rule and the licence check. If you touched a plugin or anything it is built from, also:

```sh
cargo xtask setup                          # once
cargo xtask validate --all --strictness 10
```

## The rules of this codebase

- **The dependency rule.** DSP code (`src/dsp*` of a plugin, and all of `dsp-kit`) does
  not know the plugin framework, `plugin-kit` or egui. `ui-kit` and `test-kit` do not know
  the framework either. Only `plugin-kit` and a plugin's `lib.rs`, `params.rs` and
  `editor.rs` do.
- **The rules of the audio thread.** Nothing reachable from `process` allocates, locks,
  blocks or panics.
- **Everything is block-size invariant.** The same input gives the same output and the
  same events, however the host slices it.
- **No `unsafe`.** The workspace forbids it.
- **A sound change comes with a test** that states what must be true, in words a
  musician would use.
- **Comments say why**, for someone who is new to audio programming. The examples are
  teaching material.

## Changing what plugins sound like

The snapshot tests compare against recordings in `tests/golden/`. If you meant to change
the sound: `cargo xtask golden --update`, listen to the result, and commit the new
files with the change.

## Adding an example or a template

Copy the nearest existing one. It needs: the five source files, `tests/dsp.rs` with a
`conformance` test, `benches/process.rs`, an entry in `bundler.toml`, its own CLAP ID and
VST3 class ID, a row in the README and a section in `book/src/examples.md`. A template
also needs its names listed in `xtask/src/new.rs`.

## Changing the look

`ui-kit` has tests that render every widget. Check both themes.
