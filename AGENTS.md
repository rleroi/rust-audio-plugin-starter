# Notes for AI coding assistants

This is a workspace for audio plugins (VST3, CLAP, standalone) in Rust. Read this before
changing code.

## Commands

```sh
cargo xtask ci                       # all checks: run before saying a change is done
cargo test -p <plugin>               # one plugin's tests
cargo xtask validate <plugin>        # the built plugin, checked like a host would
cargo xtask golden --update          # only when a change of sound is intended
cargo xtask new <name> --kind effect|instrument|midi-effect
cargo fmt --all
```

## Layout

- `plugins/<name>/`: the user's plugins. `examples/`: reference plugins. `templates/`:
  what `cargo xtask new` copies.
- Every plugin: `src/dsp.rs` (sound), `src/params.rs` (parameters), `src/editor.rs`
  (window), `src/lib.rs` (shell), `tests/dsp.rs`, `benches/process.rs`.
- Shared crates: `dsp-kit` (DSP), `ui-kit` (egui widgets), `test-kit`, `plugin-kit`
  (framework glue).

## The dependency rule

```text
editor.rs -> params.rs <- lib.rs -> dsp.rs -> dsp-kit
```

- `dsp.rs` and `dsp-kit` never import `nice_plug`, `plugin_kit` or `egui`.
  `cargo xtask lint-arch` fails otherwise.
- `ui-kit` and `test-kit` never import `nice_plug`.
- The DSP receives parameter values as a plain `Settings` struct, built by
  `params.settings()`. Unit conversion (dB to gain) happens there.

## The rules of the audio thread

In `Processor::process` and everything it calls:

- No allocation: no `Vec::new` with contents, `push` beyond capacity, `Box`, `String`,
  `format!`, `collect`, `to_vec`, `clone` of owning types. Allocate in `prepare`.
- No locks, no I/O, no logging, no sleeping.
- No panics: no `unwrap`, `expect`, `panic!`, unchecked indexing with values that come
  from the host. The lints flag these.
- No `unsafe` anywhere: the workspace forbids it.

## Rules about sound

- Smooth every value that scales the signal or moves a delay time (`dsp_kit::Smoother`),
  per sample.
- Output must not depend on the block size. Handle events at their sample offset. The
  `conformance` test checks audio and events.
- Latency is constant: it never changes with a parameter. Delay the dry path to match.
- `reset` clears all state; `prepare` leaves the processor freshly reset.
- Guard against denormals and NaN in feedback paths.

## Parameters

- Use the builders in `plugin_kit::params`.
- Never change or reuse a parameter `#[id]`, a `CLAP_ID` or a `VST3_CLASS_ID`.
- Parameters hold the units people think in; `settings()` converts.

## Window

- Use `plugin_kit::widgets` for controls bound to parameters, `ui_kit` for the rest;
  colours from `ui_kit::Theme`.
- DSP to window: lock-free handles (`Meter`, `Readout`, `Scope`, `HeldKeys`, `handoff`).
  Never a `Mutex` shared with the audio thread.
- Slow work (files) goes to a background task: see `examples/sampler`.

## When adding DSP

1. `Settings` and `process` in `dsp.rs`.
2. A `conformance` test with default and extreme settings, plus a test of the property
   that matters, in `tests/dsp.rs`.
3. Parameters, then controls.
4. `cargo xtask ci`.

## Do not

- Do not add dependencies without adding them to `[workspace.dependencies]`; licences are
  checked by `cargo deny` (`deny.toml`).
- Do not change the pinned framework versions (`nice-plug`, `nice-plug-egui`,
  `nice-plug-xtask`, `egui`) as part of another change.
- Do not update golden files to make a test pass unless the change of sound is intended.
