//! `cargo xtask new`: start a plugin of your own from a template.
//!
//! The templates are real crates in `templates/`. This command copies one to `plugins/`,
//! renames everything in it, gives the plugin the two IDs that hosts know it by, and adds
//! it to `bundler.toml`.

use crate::workspace::Workspace;
use anyhow::{Context, Result, bail};
use clap::ValueEnum;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// What kind of plugin to start with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Kind {
    /// Audio in, audio out: a filter, a delay, a distortion
    Effect,
    /// Notes in, audio out: a synthesizer, a sampler
    Instrument,
    /// Notes in, notes out: an arpeggiator, a chord maker
    MidiEffect,
}

/// The names a template uses for itself, in every spelling that occurs in its files.
struct Names {
    /// The folder under `templates/`.
    folder: &'static str,
    /// `my-plugin`: the package, as typed on the command line.
    package: &'static str,
    /// `my_plugin`: the crate, as written in Rust code.
    krate: &'static str,
    /// `MyPlugin`: the types.
    type_name: &'static str,
    /// `My Plugin`: what the DAW shows.
    title: &'static str,
    /// The 16 characters of the VST3 class ID.
    vst3_id: &'static str,
}

impl Kind {
    fn names(self) -> Names {
        match self {
            Kind::Effect => Names {
                folder: "effect",
                package: "template-effect",
                krate: "template_effect",
                type_name: "TemplateEffect",
                title: "Template Effect",
                vst3_id: "TemplateEffect01",
            },
            Kind::Instrument => Names {
                folder: "instrument",
                package: "template-instrument",
                krate: "template_instrument",
                type_name: "TemplateInstrument",
                title: "Template Instrument",
                vst3_id: "TemplateInstrum1",
            },
            Kind::MidiEffect => Names {
                folder: "midi-effect",
                package: "template-midi-effect",
                krate: "template_midi_effect",
                type_name: "TemplateMidiEffect",
                title: "Template MIDI Effect",
                vst3_id: "TemplateMidiFx01",
            },
        }
    }
}

/// The CLAP ID prefix that every template is written with, and `vendor.toml` starts with.
const TEMPLATE_CLAP_PREFIX: &str = "com.your-name";

/// The part of `vendor.toml` this command needs.
#[derive(Debug, Deserialize)]
struct Vendor {
    clap_id_prefix: String,
}

/// Create the plugin `name` in `plugins/`.
pub fn new(ws: &Workspace, name: &str, kind: Kind, title: Option<&str>) -> Result<()> {
    check_name(name)?;
    if ws.dependencies.contains_key(name) {
        bail!("there is already a crate called `{name}` in this workspace: pick another name");
    }
    let target = ws.root.join("plugins").join(name);
    if target.exists() {
        bail!("{} already exists", target.display());
    }
    let names = kind.names();
    let source = ws.root.join("templates").join(names.folder);
    if !source.is_dir() {
        bail!("the template {} is missing", source.display());
    }

    let title = title.map_or_else(|| title_of(name), str::to_owned);
    if title.trim().is_empty() || title.contains('"') || title.contains('\\') {
        bail!("the title must not be empty or contain quotes or backslashes");
    }
    let vendor_file = ws.root.join("vendor.toml");
    let vendor: Vendor = toml::from_str(
        &std::fs::read_to_string(&vendor_file)
            .with_context(|| format!("could not read {}", vendor_file.display()))?,
    )
    .with_context(|| format!("could not parse {}", vendor_file.display()))?;
    let clap_id = format!("{}.{name}", vendor.clap_id_prefix);
    // The moment of creation makes the ID differ from that of any other plugin, even one
    // with the same name made by somebody else from this same template.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos());
    let vst3_id = vst3_id(&format!("{clap_id} {now} {}", std::process::id()));

    let replacements = [
        // The longest and most specific first: the others are parts of them.
        (names.vst3_id.to_owned(), vst3_id.clone()),
        (format!("{TEMPLATE_CLAP_PREFIX}.{}", names.package), clap_id.clone()),
        (names.package.to_owned(), name.to_owned()),
        (names.krate.to_owned(), name.replace('-', "_")),
        (names.type_name.to_owned(), type_name_of(name)),
        (names.title.to_owned(), title.clone()),
    ];
    copy_renamed(&source, &target, &replacements)?;
    add_to_bundler(&ws.root.join("bundler.toml"), name, &title)?;
    // Renaming can change the order rustfmt wants imports in. Tidy up, so the new plugin
    // passes `cargo xtask ci` as it comes. Not being able to is no reason to fail.
    let _ = std::process::Command::new("cargo")
        .args(["fmt", "--manifest-path"])
        .arg(target.join("Cargo.toml"))
        .current_dir(&ws.root)
        .status();

    let folder = Path::new("plugins").join(name);
    println!("Created \"{title}\" in {}\n", folder.display());
    println!("    CLAP ID        {clap_id}");
    println!("    VST3 class ID  {vst3_id}");
    println!("\n    These two are how DAWs recognise the plugin. Leave them as they are.\n");
    if vendor.clap_id_prefix == TEMPLATE_CLAP_PREFIX {
        println!(
            "    Tip: the CLAP ID starts with `{TEMPLATE_CLAP_PREFIX}`, the placeholder from \
             vendor.toml.\n    Put your own name there before you give the plugin to anyone.\n"
        );
    }
    println!("Next:");
    println!("    cargo xtask dev {name}        run it as an app, restarting when you save");
    println!("    {}   the sound: start here", folder.join("src").join("dsp.rs").display());
    println!("    cargo test -p {name}          check it");
    println!("    cargo xtask install {name}    put it in your DAW");
    Ok(())
}

/// A plugin name must work as a Cargo package, as a Rust identifier and as a folder.
fn check_name(name: &str) -> Result<()> {
    let well_formed = name.starts_with(|first: char| first.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.ends_with('-')
        && !name.contains("--");
    if !well_formed {
        bail!(
            "`{name}` does not work as a plugin name. Use lowercase letters, digits and \
             dashes, starting with a letter: `my-plugin`.\n(What the DAW shows can be \
             anything: `--title \"My Plugin!\"`.)"
        );
    }
    // Names that Rust or Cargo already use for something else.
    const TAKEN: &[&str] =
        &["test", "core", "std", "alloc", "proc-macro", "self", "crate", "super"];
    if TAKEN.contains(&name) || name.starts_with("template-") {
        bail!("`{name}` is a name that is already in use for something else: pick another");
    }
    Ok(())
}

/// `my-plugin` -> `My Plugin`.
fn title_of(name: &str) -> String {
    let words: Vec<String> = name.split('-').map(capitalized).collect();
    words.join(" ")
}

/// `my-plugin` -> `MyPlugin`.
fn type_name_of(name: &str) -> String {
    name.split('-').map(capitalized).collect()
}

fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters
        .next()
        .map_or_else(String::new, |first| first.to_ascii_uppercase().to_string() + letters.as_str())
}

/// Sixteen letters and digits, made from `seed`: a VST3 class ID.
fn vst3_id(seed: &str) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    Sha256::digest(seed.as_bytes())
        .iter()
        .take(16)
        .map(|byte| char::from(ALPHABET[usize::from(*byte) % ALPHABET.len()]))
        .collect()
}

fn renamed(text: &str, replacements: &[(String, String)]) -> String {
    replacements.iter().fold(text.to_owned(), |text, (from, to)| text.replace(from, to))
}

/// Copy the folder `source` to `target`, applying `replacements` to every file.
fn copy_renamed(source: &Path, target: &Path, replacements: &[(String, String)]) -> Result<()> {
    std::fs::create_dir_all(target)
        .with_context(|| format!("could not create {}", target.display()))?;
    let entries = std::fs::read_dir(source)
        .with_context(|| format!("could not read {}", source.display()))?;
    for entry in entries {
        let entry = entry?;
        let from = entry.path();
        let to: PathBuf = target.join(renamed(&entry.file_name().to_string_lossy(), replacements));
        if from.is_dir() {
            // Build output, should a template ever be built on its own.
            if entry.file_name() != "target" {
                copy_renamed(&from, &to, replacements)?;
            }
            continue;
        }
        match std::fs::read_to_string(&from) {
            Ok(text) => std::fs::write(&to, renamed(&text, replacements)),
            // Not text (a recording for a snapshot test, an image): copy it as it is.
            Err(_) => std::fs::copy(&from, &to).map(|_| ()),
        }
        .with_context(|| format!("could not write {}", to.display()))?;
    }
    Ok(())
}

/// Tell the bundler what the plugin is called in the DAW.
fn add_to_bundler(file: &Path, name: &str, title: &str) -> Result<()> {
    let mut text = std::fs::read_to_string(file).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("\n[{name}]\nname = \"{title}\"\n"));
    std::fs::write(file, text).with_context(|| format!("could not write {}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder in the system's temporary folder, removed again at the end of the test.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("xtask-new-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Self(folder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn names_are_spelled_the_way_each_place_wants_them() {
        assert_eq!(title_of("my-first-delay"), "My First Delay");
        assert_eq!(type_name_of("my-first-delay"), "MyFirstDelay");
        assert_eq!(type_name_of("fuzz2"), "Fuzz2");
    }

    #[test]
    fn only_names_that_work_everywhere_are_accepted() {
        for good in ["fuzz", "my-plugin", "delay2", "a-b-c"] {
            assert!(check_name(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "My-Plugin",
            "2fuzz",
            "my_plugin",
            "my plugin",
            "-fuzz",
            "fuzz-",
            "a--b",
            "test",
            "template-effect",
        ] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_class_id_is_sixteen_letters_and_digits_and_differs_per_seed() {
        let (one, other) = (vst3_id("com.me.fuzz 1"), vst3_id("com.me.fuzz 2"));
        assert_eq!(one.len(), 16);
        assert!(one.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(one, other);
        assert_eq!(one, vst3_id("com.me.fuzz 1"));
    }

    /// Every template, copied and renamed, has nothing of the template left in it.
    #[test]
    fn a_new_plugin_has_no_trace_of_its_template() -> Result<()> {
        let templates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("templates");
        for kind in [Kind::Effect, Kind::Instrument, Kind::MidiEffect] {
            let names = kind.names();
            let scratch = Scratch::new(names.folder);
            let replacements = [
                (names.vst3_id.to_owned(), "AbCdEfGhIjKlMnOp".to_owned()),
                (
                    format!("{TEMPLATE_CLAP_PREFIX}.{}", names.package),
                    "com.me.space-fuzz".to_owned(),
                ),
                (names.package.to_owned(), "space-fuzz".to_owned()),
                (names.krate.to_owned(), "space_fuzz".to_owned()),
                (names.type_name.to_owned(), "SpaceFuzz".to_owned()),
                (names.title.to_owned(), "Space Fuzz".to_owned()),
            ];
            copy_renamed(&templates.join(names.folder), &scratch.0, &replacements)?;

            let mut files = vec![scratch.0.join("Cargo.toml")];
            for folder in ["src", "tests", "benches"] {
                for entry in std::fs::read_dir(scratch.0.join(folder))? {
                    files.push(entry?.path());
                }
            }
            assert!(files.len() >= 8, "{}: only {} files", names.folder, files.len());
            for file in files {
                let text = std::fs::read_to_string(&file)?;
                assert!(
                    !text.to_lowercase().contains("template"),
                    "{} still mentions the template",
                    file.display()
                );
            }
            let shell = std::fs::read_to_string(scratch.0.join("src").join("lib.rs"))?;
            assert!(shell.contains("*b\"AbCdEfGhIjKlMnOp\""), "{}: VST3 ID", names.folder);
            assert!(shell.contains("\"com.me.space-fuzz\""), "{}: CLAP ID", names.folder);
            assert!(shell.contains("pub struct SpaceFuzz"), "{}: type", names.folder);
            assert!(shell.contains("\"Space Fuzz\""), "{}: title", names.folder);
        }
        Ok(())
    }

    #[test]
    fn the_plugin_is_added_to_the_bundler_file() -> Result<()> {
        let scratch = Scratch::new("bundler");
        std::fs::create_dir_all(&scratch.0)?;
        let file = scratch.0.join("bundler.toml");
        std::fs::write(&file, "[gain]\nname = \"Starter Gain\"")?;
        add_to_bundler(&file, "space-fuzz", "Space Fuzz")?;
        let text = std::fs::read_to_string(&file)?;
        assert_eq!(
            text,
            "[gain]\nname = \"Starter Gain\"\n\n[space-fuzz]\nname = \"Space Fuzz\"\n"
        );
        Ok(())
    }
}
