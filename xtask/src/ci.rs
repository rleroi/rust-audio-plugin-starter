//! The checks: tests, audio snapshots, benchmarks, and `cargo xtask ci`, which runs
//! everything the CI server runs.

use crate::lint_arch::lint_arch;
use crate::run::{cargo, note, run, step, with_cargo_on_path};
use crate::tools;
use crate::workspace::{Plugin, Workspace};
use anyhow::{Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The outcome of one step of `cargo xtask ci`.
enum Outcome {
    Passed,
    Failed(String),
    Skipped(&'static str),
}

/// Run every check. All of them run even when one fails, so one run shows everything.
pub fn ci(ws: &Workspace) -> Result<()> {
    let mut report: Vec<(&str, Outcome)> = Vec::new();
    let mut check = |name: &'static str, result: Result<()>| {
        report.push((
            name,
            match result {
                Ok(()) => Outcome::Passed,
                Err(error) => Outcome::Failed(format!("{error:#}")),
            },
        ));
    };

    step("Formatting  (fix with: cargo fmt --all)");
    check("Formatting", run(cargo().args(["fmt", "--all", "--", "--check"])));

    step("Lints");
    check(
        "Lints",
        run(cargo().args(["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"])),
    );

    step("Tests");
    check("Tests", run(cargo().args(["test", "--workspace"])));

    step("Documentation");
    check(
        "Documentation",
        run(cargo().args(["doc", "--workspace", "--no-deps"]).env("RUSTDOCFLAGS", "-D warnings")),
    );

    step("Architecture");
    check("Architecture", lint_arch(ws));

    step("Licences of dependencies");
    match tools::cargo_deny(ws) {
        Some(cargo_deny) => {
            let mut command = Command::new(cargo_deny);
            check("Licences", run(with_cargo_on_path(&mut command).arg("check")));
        }
        None => {
            note("cargo-deny is not installed: skipped. `cargo xtask setup` installs it.");
            report.push(("Licences", Outcome::Skipped("cargo-deny is not installed")));
        }
    }

    step("Summary");
    let mut failed = 0;
    for (name, outcome) in &report {
        match outcome {
            Outcome::Passed => println!("    passed   {name}"),
            Outcome::Skipped(reason) => println!("    skipped  {name} ({reason})"),
            Outcome::Failed(error) => {
                failed += 1;
                println!("    FAILED   {name}: {error}");
            }
        }
    }
    if failed > 0 {
        bail!("{failed} check(s) failed");
    }
    Ok(())
}

/// Run the tests of the given plugins, or of the whole workspace.
pub fn test(plugins: &[&Plugin]) -> Result<()> {
    run(&mut test_command(plugins))
}

/// Compare what the plugins sound like with the accepted recordings in `tests/golden`, or
/// (`update`) accept what they sound like now.
pub fn golden(ws: &Workspace, plugins: &[&Plugin], update: bool) -> Result<()> {
    let mut command = test_command(plugins);
    if update {
        step("Accepting the current sound as the new truth");
        run(command.env("UPDATE_GOLDEN", "1"))?;
        note("Golden files updated. Listen to them and look at `git status` before you commit.");
        return Ok(());
    }

    step("Comparing with the accepted sound");
    let result = run(command.env_remove("UPDATE_GOLDEN"));
    let leftovers = actual_files(&ws.root);
    if !leftovers.is_empty() {
        println!("\nSomething sounds different from the accepted recording. Listen to both:");
        for actual in &leftovers {
            let shown = actual.strip_prefix(&ws.root).unwrap_or(actual);
            let golden = shown.to_string_lossy().replace(".actual.wav", ".wav");
            println!("    now:      {}\n    accepted: {golden}", shown.display());
        }
        println!("If the change is what you wanted:  cargo xtask golden --update");
    }
    result
}

/// Measure how much CPU the DSP of each plugin needs.
pub fn bench(plugins: &[&Plugin]) -> Result<()> {
    let mut measured = 0;
    for plugin in plugins {
        if !plugin.dir.join("benches/process.rs").is_file() {
            continue;
        }
        step(format!("Measuring {}", plugin.package));
        run(cargo().args(["bench", "-p", &plugin.package, "--bench", "process"]))?;
        measured += 1;
    }
    if measured == 0 {
        bail!("none of these plugins has a benchmark (benches/process.rs)");
    }
    note("\"% of one core\" is the share of a CPU core the DSP needs to keep up with real time.");
    Ok(())
}

fn test_command(plugins: &[&Plugin]) -> Command {
    let mut command = cargo();
    command.arg("test");
    if plugins.is_empty() {
        command.arg("--workspace");
    }
    for plugin in plugins {
        command.args(["-p", &plugin.package]);
    }
    command
}

/// The `*.actual.wav` files that failing snapshot tests have left behind.
fn actual_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for folder in ["plugins", "examples", "templates", "crates"] {
        collect_actual_files(&root.join(folder), &mut found);
    }
    found.sort();
    found
}

fn collect_actual_files(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                collect_actual_files(&path, found);
            }
        } else if name.ends_with(".actual.wav") {
            found.push(path);
        }
    }
}
