//! Turns the workspace's `vendor.toml` into Rust constants (see `src/vendor.rs`), so your name
//! is written down in exactly one place.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs, process};

/// The keys every `vendor.toml` must have, and the constant each one becomes.
const KEYS: [(&str, &str, &str); 3] = [
    ("name", "NAME", "Who makes the plugins. Shown by the host next to every plugin."),
    ("url", "URL", "Your website."),
    ("email", "EMAIL", "Where users can reach you."),
];

fn main() {
    let Some(manifest_dir) = env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from) else {
        fail("CARGO_MANIFEST_DIR is not set: run this through cargo");
    };
    let Some(out_dir) = env::var_os("OUT_DIR").map(PathBuf::from) else {
        fail("OUT_DIR is not set: run this through cargo");
    };
    let Some(vendor_file) = find_upwards(&manifest_dir, "vendor.toml") else {
        fail("no vendor.toml found in the workspace root: it says who makes these plugins");
    };
    println!("cargo::rerun-if-changed={}", vendor_file.display());

    let text = match fs::read_to_string(&vendor_file) {
        Ok(text) => text,
        Err(error) => fail(&format!("cannot read {}: {error}", vendor_file.display())),
    };

    let mut code = String::new();
    for (key, constant, doc) in KEYS {
        let Some(value) = value_of(&text, key) else {
            fail(&format!("{} needs a line like: {key} = \"...\"", vendor_file.display()));
        };
        // `{value:?}` writes the text as a Rust string literal, quotes and escapes included.
        let _ = writeln!(code, "/// {doc}\npub const {constant}: &str = {value:?};");
    }
    if let Err(error) = fs::write(out_dir.join("vendor.rs"), code) {
        fail(&format!("cannot write vendor.rs: {error}"));
    }
}

/// The first file called `name` in `start` or one of the directories above it.
fn find_upwards(start: &Path, name: &str) -> Option<PathBuf> {
    start.ancestors().map(|directory| directory.join(name)).find(|candidate| candidate.is_file())
}

/// The value of a `key = "value"` line. This is all of TOML that `vendor.toml` uses, so a
/// full parser (and the time to compile one) is not needed.
fn value_of(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        if name.trim() != key {
            return None;
        }
        let value = value.trim().strip_prefix('"')?;
        let end = value.find('"')?;
        Some(value[..end].to_owned())
    })
}

/// Stop the build with a message that cargo shows as an error.
fn fail(message: &str) -> ! {
    println!("cargo::error={message}");
    process::exit(1);
}
