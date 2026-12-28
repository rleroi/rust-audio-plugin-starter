//! Checking plugins with the validators: programs that load a plugin like a DAW would and
//! try everything a DAW might do, including the unusual things.

use crate::run::{capture, find_on_path, note, step, without_colors};
use crate::tools;
use crate::workspace::{Plugin, Workspace};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// How hard pluginval tries, 1 to 10. Hosts that test plugins expect 5.
    pub strictness: u8,
}

/// Validate the bundles of `plugins` in `target/bundled`. An error if any check fails.
pub fn validate(ws: &Workspace, plugins: &[&Plugin], options: Options) -> Result<()> {
    let pluginval = tools::pluginval(ws);
    let clap_validator = tools::clap_validator(ws);
    if pluginval.is_none() || clap_validator.is_none() {
        bail!("the validators are not installed yet. Get them with:\n\n    cargo xtask setup\n");
    }
    let logs = ws.target_dir.join("validation");
    fs::create_dir_all(&logs)?;

    let mut failures = Vec::new();
    for plugin in plugins {
        step(format!("Validating {}", plugin.name));

        let vst3 = ws.bundled_dir().join(plugin.vst3_file_name());
        if let (Some(program), true) = (&pluginval, vst3.exists()) {
            let log = logs.join(format!("{}-pluginval.log", plugin.package));
            let mut command = pluginval_command(program);
            command
                .args(["--strictness-level", &options.strictness.to_string()])
                .arg("--validate-in-process")
                .arg("--output-dir")
                .arg(&logs)
                .arg("--validate")
                .arg(&vst3);
            let result = capture(&mut command)?;
            fs::write(&log, &result.text)?;
            if result.success {
                note(format!("VST3  passed pluginval at strictness {}", options.strictness));
            } else {
                note("VST3  FAILED pluginval. The end of its report:");
                print_tail(&result.text, 30);
                note(format!("full report: {}", log.display()));
                failures.push(format!("{} (VST3)", plugin.package));
            }
        }

        let clap = ws.bundled_dir().join(plugin.clap_file_name());
        if let (Some(program), true) = (&clap_validator, clap.exists()) {
            let log = logs.join(format!("{}-clap-validator.log", plugin.package));
            let result = capture(Command::new(program).arg("validate").arg(&clap))?;
            let text = without_colors(&result.text);
            fs::write(&log, &text)?;
            let summary = text.lines().rev().find(|line| line.contains("tests run"));
            if result.success {
                note(format!("CLAP  passed clap-validator: {}", summary.unwrap_or("ok").trim()));
            } else {
                note("CLAP  FAILED clap-validator. What went wrong:");
                let failed =
                    capture(Command::new(program).args(["validate", "--only-failed"]).arg(&clap))?;
                print_tail(&without_colors(&failed.text), 60);
                note(format!("full report: {}", log.display()));
                failures.push(format!("{} (CLAP)", plugin.package));
            }
        }

        if !vst3.exists() && !clap.exists() {
            failures.push(format!("{} (no bundles found)", plugin.package));
        }
    }

    if failures.is_empty() {
        step("All plugins passed");
        Ok(())
    } else {
        bail!("validation failed for: {}", failures.join(", "));
    }
}

/// pluginval opens the plugin's window, so on Linux it needs a display. On a machine without
/// one (CI), run it inside a virtual display when that is available.
fn pluginval_command(program: &Path) -> Command {
    let headless = cfg!(target_os = "linux")
        && std::env::var_os("DISPLAY").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_none();
    match find_on_path("xvfb-run").filter(|_| headless) {
        Some(xvfb) => {
            let mut command = Command::new(xvfb);
            command.arg("--auto-servernum").arg(program);
            command
        }
        None => Command::new(program),
    }
}

fn print_tail(text: &str, lines: usize) {
    let all: Vec<&str> = text.lines().collect();
    for line in &all[all.len().saturating_sub(lines)..] {
        println!("      {line}");
    }
}

/// Make sure the tools are there before a long build starts.
pub fn require_tools(ws: &Workspace) -> Result<()> {
    tools::pluginval(ws)
        .and(tools::clap_validator(ws))
        .map(|_| ())
        .context("the validators are not installed yet. Get them with:\n\n    cargo xtask setup\n")
}
