//! Building plugins and wrapping them up as `.vst3` and `.clap` bundles.

use crate::run::{cargo, note, run, step};
use crate::workspace::{Plugin, Workspace};
use anyhow::{Context, Result, bail};

/// The two kinds of Mac a universal build runs on.
const MAC_TARGETS: [&str; 2] = ["x86_64-apple-darwin", "aarch64-apple-darwin"];

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// A debug build: slower, but it stops with a message when `process` allocates memory.
    pub debug: bool,
    /// macOS: one bundle that runs on both Apple Silicon and Intel.
    pub universal: bool,
    /// Also build the plugin as an app of its own.
    pub standalone: bool,
}

/// Build `plugins` and put their bundles in `target/bundled`.
pub fn bundle(ws: &Workspace, plugins: &[&Plugin], options: Options) -> Result<()> {
    if options.universal && !cfg!(target_os = "macos") {
        bail!(
            "`--universal` makes one plugin for both Apple Silicon and Intel Macs, so it only \
             works on a Mac"
        );
    }

    let mut args: Vec<String> = Vec::new();
    if !options.debug {
        args.push("--release".to_owned());
    }
    let targets: Vec<Option<&str>> = if options.universal {
        MAC_TARGETS.iter().copied().map(Some).collect()
    } else {
        vec![None]
    };

    let names: Vec<&str> = plugins.iter().map(|plugin| plugin.package.as_str()).collect();
    step(format!("Building {}", names.join(", ")));
    for target in targets {
        // The app needs a feature that not every plugin has, so those are built separately.
        let (with_app, without_app): (Vec<&Plugin>, Vec<&Plugin>) =
            plugins.iter().partition(|plugin| options.standalone && plugin.standalone);
        build(&without_app, &args, target, false)?;
        build(&with_app, &args, target, true)?;
    }

    for plugin in plugins {
        // Prints where each bundle went.
        nice_plug_xtask::bundle(&ws.target_dir, &plugin.package, &args, options.universal)
            .with_context(|| format!("could not bundle `{}`", plugin.package))?;
    }
    note(format!("Bundles are in {}", ws.bundled_dir().display()));
    Ok(())
}

fn build(plugins: &[&Plugin], args: &[String], target: Option<&str>, app: bool) -> Result<()> {
    if plugins.is_empty() {
        return Ok(());
    }
    let mut command = cargo();
    command.arg("build").args(args);
    for plugin in plugins {
        command.args(["-p", &plugin.package]);
    }
    if app {
        command.args(["--features", "standalone"]);
    }
    if let Some(target) = target {
        command.arg(format!("--target={target}"));
    }
    run(&mut command).with_context(|| match target {
        Some(target) => format!(
            "the build for {target} failed. Is that target installed? \
             (`rustup target add {target}`)"
        ),
        None => "the build failed".to_owned(),
    })
}
