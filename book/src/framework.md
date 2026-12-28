# The framework underneath

A plugin has to speak VST3 and CLAP: binary interfaces with many details. A framework
does that. This template uses [nice-plug](https://codeberg.org/nice-plug/nice-plug) for
it, and this page explains why, and what to do if that has to change.

## The situation

There is no settled plugin framework for Rust.

- **nih-plug** was the standard for years. Its development has stopped.
- **nice-plug** is its continuation: the same design, kept up to date, published on
  crates.io. At the time this template was made, it was looking for a new maintainer.
- Other frameworks are young and still changing fast.

So the template is built to not depend on any of them more than necessary.

## How the template protects you

**Exact versions.** The root `Cargo.toml` pins the framework to exact versions
(`=0.4.2`), and `Cargo.lock` is committed. What you build today, you can build next year:
versions on crates.io do not disappear.

**A thin shell.** Only `plugin-kit` and three files per plugin (`lib.rs`, `params.rs`,
`editor.rs`) know the framework. Your DSP, its tests and the widgets do not.
`cargo xtask lint-arch` keeps it that way.

**A prepared way out**, in three steps of increasing effort:

### Step 1: patch

A bug in the framework that upstream has not fixed: fork the repository, fix it there,
and point Cargo at your fork. The root `Cargo.toml` has the block ready, commented out:

```toml
[patch.crates-io]
nice-plug        = { git = "https://codeberg.org/YOUR-NAME/nice-plug.git", branch = "fixes" }
nice-plug-core   = { git = "https://codeberg.org/YOUR-NAME/nice-plug.git", branch = "fixes" }
nice-plug-derive = { git = "https://codeberg.org/YOUR-NAME/nice-plug.git", branch = "fixes" }
nice-log         = { git = "https://codeberg.org/YOUR-NAME/nice-plug.git", branch = "fixes" }
nice-plug-egui   = { git = "https://codeberg.org/YOUR-NAME/nice-plug.git", branch = "fixes" }
```

Uncomment, run `cargo update -p nice-plug`, build. Nothing else changes. The branch must
have the same version numbers as the pinned ones, or Cargo ignores the patch (it says so
in a warning).

This was tried when the template was made: the workspace builds against the upstream
repository instead of crates.io.

### Step 2: your own fork

If upstream stops for good, your fork is your framework. It is ordinary Rust, a few
thousand lines per plugin format, and you only need the parts you use.

### Step 3: another framework

Rewrite `plugin-kit` (about a thousand lines) and the `lib.rs` and `params.rs` of each
plugin against the new framework. `dsp.rs`, the tests, `dsp-kit`, `ui-kit` and `test-kit`
stay as they are. If the new framework does not use egui, the `editor.rs` files and
`ui-kit` need porting as well; frameworks with egui support are the easy case.

## Updating the framework

Dependabot is told to leave the pinned framework versions alone. To update on purpose:

1. Read the framework's changelog.
2. Change the versions in the root `Cargo.toml`: `nice-plug`, `nice-plug-egui`,
   `nice-plug-xtask`, and `egui` if the new `nice-plug-egui` wants another one.
3. `cargo xtask ci` and `cargo xtask validate --all --strictness 10`.
4. Test in your hosts.

## Audio Units, later

Logic Pro and GarageBand only load Audio Units. The framework does not make them. The
practical way is to wrap the CLAP plugin: the
[clap-wrapper](https://github.com/free-audio/clap-wrapper) project builds an AUv2 plugin
that loads your CLAP plugin inside. That needs a C++ toolchain and CMake, and full Xcode
for validation with `auval`; it is why Audio Units are left out of this version.

## Why not write an own framework?

It would remove the dependency, and replace it with a project larger than everything
else in this template together, in the area where mistakes are hardest to find: every
host has its own reading of the plugin standards. A pinned, forkable framework gives the
same independence for a fraction of the work.
