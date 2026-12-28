//! The plugin as an app of its own, without a DAW: `cargo xtask dev gain`.
//!
//! Handy while developing: it starts in a second, and with `cargo xtask dev` it restarts
//! whenever you save a file.

use nice_plug::prelude::nice_export_standalone;

fn main() {
    nice_export_standalone::<gain::Gain>();
}
