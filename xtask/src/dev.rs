//! `cargo xtask dev <plugin>`: run a plugin as an app and restart it whenever the code changes.

use crate::run::{cargo, executable_name, note, run, step};
use crate::workspace::{Plugin, Workspace};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, SystemTime};

/// The standalone app plays a drum loop into effects when this is set, so there is something
/// to listen to. Must be the same name as `plugin_kit::DEV_SIGNAL_VARIABLE`.
const DEV_SIGNAL_VARIABLE: &str = "PLUGIN_DEV_SIGNAL";

const POLL_EVERY: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub release: bool,
    /// Do not feed the drum loop into effects.
    pub no_signal: bool,
    /// Passed on to the app, for example `--backend jack` or `--midi-input "My keyboard"`.
    pub app_args: Vec<String>,
}

pub fn dev(ws: &Workspace, plugin: &Plugin, options: &Options) -> Result<()> {
    if !plugin.standalone {
        bail!(
            "`{}` cannot run as an app: its Cargo.toml has no `standalone` feature (compare \
             with examples/gain/Cargo.toml)",
            plugin.package
        );
    }
    // Code that the plugin is made of: its own folder and the shared crates.
    let watched = [plugin.dir.clone(), ws.root.join("crates")];

    step(format!("Building {}", plugin.package));
    let mut seen = fingerprint(&watched);
    while let Err(error) = build(plugin, options) {
        println!("\n{error:#}");
        note("Waiting for you to fix it: the build starts again when a file changes...");
        seen = wait_for_change(&watched, seen);
    }

    loop {
        let mut app = launch(ws, plugin, options)?;
        note(
            "Running. Save a file to rebuild and restart; close the window or press Ctrl+C to stop.",
        );
        loop {
            std::thread::sleep(POLL_EVERY);
            if app.try_wait()?.is_some() {
                return Ok(()); // the window was closed
            }
            let now = fingerprint(&watched);
            if now == seen {
                continue;
            }
            seen = now;
            step("Change detected, rebuilding");
            match build(plugin, options) {
                Ok(()) => {
                    stop(&mut app);
                    break; // start the new version
                }
                Err(error) => {
                    println!("\n{error:#}");
                    note("The app keeps running the last version that built.");
                }
            }
        }
    }
}

fn build(plugin: &Plugin, options: &Options) -> Result<()> {
    let mut command = cargo();
    command.args(["build", "-p", &plugin.package, "--features", "standalone"]);
    if options.release {
        command.arg("--release");
    }
    run(&mut command)
}

/// Start the app from a copy, so the next build can replace the original while this one is
/// still running (Windows does not allow overwriting a running program).
fn launch(ws: &Workspace, plugin: &Plugin, options: &Options) -> Result<Child> {
    let profile = if options.release { "release" } else { "debug" };
    let built = ws.target_dir.join(profile).join(executable_name(&plugin.package));
    let running = ws.target_dir.join("dev").join(executable_name(&plugin.package));
    if let Some(parent) = running.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(&built, &running)
        .with_context(|| format!("could not find the built app at {}", built.display()))?;

    let mut command = Command::new(&running);
    command.args(&options.app_args);
    if !options.no_signal {
        command.env(DEV_SIGNAL_VARIABLE, "1");
    }
    command.spawn().with_context(|| format!("could not start {}", running.display()))
}

fn stop(app: &mut Child) {
    let _ = app.kill();
    let _ = app.wait();
}

/// What the source files look like right now: how many there are and when the newest changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fingerprint {
    files: usize,
    newest: Option<SystemTime>,
}

fn fingerprint(folders: &[PathBuf]) -> Fingerprint {
    let mut result = Fingerprint { files: 0, newest: None };
    for folder in folders {
        scan(folder, &mut result);
    }
    result
}

fn scan(folder: &Path, result: &mut Fingerprint) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // Not source code: build output, hidden folders, and sounds written by failing tests.
        if name.starts_with('.') || name == "target" || name.ends_with(".actual.wav") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else { continue };
        if metadata.is_dir() {
            scan(&entry.path(), result);
        } else {
            result.files += 1;
            result.newest = result.newest.max(metadata.modified().ok());
        }
    }
}

fn wait_for_change(folders: &[PathBuf], seen: Fingerprint) -> Fingerprint {
    loop {
        std::thread::sleep(POLL_EVERY);
        let now = fingerprint(folders);
        if now != seen {
            return now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fingerprint_changes_when_a_file_is_added_or_touched() {
        let folder = std::env::temp_dir().join(format!("xtask-dev-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("src")).unwrap();
        fs::create_dir_all(folder.join("target")).unwrap();
        fs::write(folder.join("src/lib.rs"), "one").unwrap();
        let folders = [folder.clone()];

        let before = fingerprint(&folders);
        assert_eq!(before.files, 1);
        assert_eq!(fingerprint(&folders), before, "nothing changed");

        fs::write(folder.join("src/dsp.rs"), "two").unwrap();
        let added = fingerprint(&folders);
        assert_ne!(added, before);

        // Build output and test leftovers do not count.
        fs::write(folder.join("target/app"), "binary").unwrap();
        fs::write(folder.join("src/sound.actual.wav"), "riff").unwrap();
        assert_eq!(fingerprint(&folders), added);

        fs::remove_dir_all(&folder).unwrap();
    }
}
