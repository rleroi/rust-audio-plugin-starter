//! `cargo xtask doctor`: is this computer ready to build plugins?

use crate::install::{self, System};
use crate::run::{cargo, find_on_path, first_line, succeeds};
use crate::tools;
use crate::workspace::Workspace;
use anyhow::{Result, bail};
use std::fs;
use std::process::Command;

/// What `pkg-config` calls the libraries a plugin window needs on Linux, and the Debian/Ubuntu
/// packages that provide them.
const LINUX_GUI_LIBRARIES: &[&str] = &[
    "x11-xcb",
    "xcb",
    "xcb-dri2",
    "xcb-icccm",
    "xcb-shape",
    "xcb-xfixes",
    "xcursor",
    "xkbcommon",
    "gl",
];
const LINUX_GUI_PACKAGES: &str = "libx11-xcb-dev libxcb1-dev libxcb-dri2-0-dev libxcb-icccm4-dev \
                                  libxcb-shape0-dev libxcb-xfixes0-dev libxcursor-dev \
                                  libxkbcommon-dev libgl-dev";
/// ...and what the standalone app needs to make sound.
const LINUX_AUDIO_LIBRARIES: &[&str] = &["alsa", "jack"];
const LINUX_AUDIO_PACKAGES: &str = "libasound2-dev libjack-dev";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Good,
    /// Works, but something is worth knowing or doing.
    Advice,
    /// Building plugins will not work until this is fixed.
    Problem,
}

struct Finding {
    verdict: Verdict,
    what: String,
    /// What to do about it.
    fix: Option<String>,
}

fn good(what: impl Into<String>) -> Finding {
    Finding { verdict: Verdict::Good, what: what.into(), fix: None }
}

fn advice(what: impl Into<String>, fix: impl Into<String>) -> Finding {
    Finding { verdict: Verdict::Advice, what: what.into(), fix: Some(fix.into()) }
}

fn problem(what: impl Into<String>, fix: impl Into<String>) -> Finding {
    Finding { verdict: Verdict::Problem, what: what.into(), fix: Some(fix.into()) }
}

pub fn doctor(ws: &Workspace) -> Result<()> {
    println!("Checking this computer...\n");
    let mut findings = Vec::new();
    findings.extend(rust(ws));
    findings.extend(platform());
    findings.extend(validators(ws));
    findings.extend(plugin_folders());
    findings.extend(vendor(ws));

    for finding in &findings {
        let mark = match finding.verdict {
            Verdict::Good => "  ok ",
            Verdict::Advice => " note",
            Verdict::Problem => " FIX ",
        };
        println!("{mark}  {}", finding.what);
        if let Some(fix) = &finding.fix {
            for line in fix.lines() {
                println!("         {line}");
            }
        }
    }

    let problems = findings.iter().filter(|finding| finding.verdict == Verdict::Problem).count();
    println!();
    if problems > 0 {
        bail!("{problems} thing(s) to fix before plugins will build (marked FIX above)");
    }
    println!("Ready. Next: cargo xtask dev gain");
    Ok(())
}

fn rust(ws: &Workspace) -> Vec<Finding> {
    let mut findings = Vec::new();
    let pinned = pinned_toolchain(ws);
    match first_line(Command::new("rustc").arg("--version")) {
        Some(version) => match &pinned {
            Some(pinned) if !version.contains(pinned.as_str()) => findings.push(advice(
                format!("{version}, but this workspace is tested with Rust {pinned}"),
                "Install Rust through rustup (https://rustup.rs): it reads rust-toolchain.toml \
                 and uses the right version by itself.",
            )),
            _ => findings.push(good(version)),
        },
        None => findings.push(problem("Rust is not installed", "Get it from https://rustup.rs")),
    }
    for (tool, component) in [("fmt", "rustfmt"), ("clippy", "clippy")] {
        if succeeds(cargo().args([tool, "--version"])) {
            findings.push(good(format!("{component} is installed")));
        } else {
            findings.push(advice(
                format!("{component} is missing (needed for `cargo xtask ci`)"),
                format!("rustup component add {component}"),
            ));
        }
    }
    findings
}

/// The `channel = "..."` line of `rust-toolchain.toml`.
fn pinned_toolchain(ws: &Workspace) -> Option<String> {
    let text = fs::read_to_string(ws.root.join("rust-toolchain.toml")).ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    Some(table.get("toolchain")?.get("channel")?.as_str()?.to_owned())
}

fn platform() -> Vec<Finding> {
    match System::current() {
        System::MacOs => {
            let mut findings = Vec::new();
            if succeeds(Command::new("xcode-select").arg("--print-path")) {
                findings.push(good("Xcode command line tools are installed"));
            } else {
                findings.push(problem(
                    "The Xcode command line tools are missing (compiler and linker)",
                    "xcode-select --install",
                ));
            }
            let installed =
                first_lines(Command::new("rustup").args(["target", "list", "--installed"]));
            let both = ["x86_64-apple-darwin", "aarch64-apple-darwin"]
                .iter()
                .all(|target| installed.iter().any(|line| line == target));
            if both {
                findings.push(good("Both Mac targets are installed (for `--universal` builds)"));
            } else {
                findings.push(advice(
                    "Only this Mac's own kind of processor is set up",
                    "Fine for developing. To ship one plugin for Apple Silicon and Intel:\n\
                     rustup target add x86_64-apple-darwin aarch64-apple-darwin",
                ));
            }
            findings
        }
        System::Windows => {
            let host = first_lines(Command::new("rustc").arg("-vV"))
                .into_iter()
                .find_map(|line| line.strip_prefix("host: ").map(str::to_owned))
                .unwrap_or_default();
            if host.ends_with("msvc") {
                vec![good(format!("Rust uses the Microsoft toolchain ({host})"))]
            } else {
                vec![advice(
                    format!("Rust is set up for `{host}`"),
                    "Plugins are tested with the Microsoft toolchain. Install the \"Desktop \
                     development with C++\" workload of the Visual Studio Build Tools, then:\n\
                     rustup default stable-x86_64-pc-windows-msvc",
                )]
            }
        }
        System::Linux => {
            if find_on_path("pkg-config").is_none() {
                return vec![problem(
                    "pkg-config is missing, so libraries cannot be found",
                    format!("sudo apt install pkg-config {LINUX_GUI_PACKAGES}"),
                )];
            }
            let missing = |libraries: &[&str]| -> Vec<String> {
                libraries
                    .iter()
                    .filter(|library| {
                        !succeeds(Command::new("pkg-config").args(["--exists", library]))
                    })
                    .map(|library| (*library).to_owned())
                    .collect()
            };
            let mut findings = Vec::new();
            match missing(LINUX_GUI_LIBRARIES).as_slice() {
                [] => findings.push(good("The libraries for plugin windows are installed")),
                missing => findings.push(problem(
                    format!("Libraries for plugin windows are missing: {}", missing.join(", ")),
                    format!("sudo apt install {LINUX_GUI_PACKAGES}\n(other distributions: the same libraries under their own names)"),
                )),
            }
            match missing(LINUX_AUDIO_LIBRARIES).as_slice() {
                [] => findings.push(good("The audio libraries for the standalone app are installed")),
                missing => findings.push(advice(
                    format!("Audio libraries are missing: {}", missing.join(", ")),
                    format!("Only `cargo xtask dev` needs them:\nsudo apt install {LINUX_AUDIO_PACKAGES}"),
                )),
            }
            findings
        }
    }
}

fn validators(ws: &Workspace) -> Vec<Finding> {
    let tools = [
        ("pluginval", tools::pluginval(ws)),
        ("clap-validator", tools::clap_validator(ws)),
        ("cargo-deny", tools::cargo_deny(ws)),
    ];
    let missing: Vec<&str> =
        tools.iter().filter(|(_, path)| path.is_none()).map(|(name, _)| *name).collect();
    if missing.is_empty() {
        vec![good("pluginval, clap-validator and cargo-deny are installed")]
    } else {
        let mut fix = String::from("cargo xtask setup");
        if find_on_path("curl").is_none() {
            fix.push_str("\n(that needs `curl`, which is missing too)");
        }
        vec![advice(
            format!(
                "Not installed yet: {} (for `cargo xtask validate` and `ci`)",
                missing.join(", ")
            ),
            fix,
        )]
    }
}

fn plugin_folders() -> Vec<Finding> {
    match install::folders(false) {
        Ok(folders) => vec![good(format!(
            "`cargo xtask install` copies plugins to {} and {}",
            folders.vst3.display(),
            folders.clap.display()
        ))],
        Err(error) => vec![advice(
            format!("Could not work out your plugin folders: {error}"),
            "`cargo xtask install` will not work; copy the bundles from target/bundled by hand.",
        )],
    }
}

fn vendor(ws: &Workspace) -> Vec<Finding> {
    let text = fs::read_to_string(ws.root.join("vendor.toml")).unwrap_or_default();
    if text.contains("\"Your Name\"") {
        vec![advice(
            "vendor.toml still says \"Your Name\"",
            "Put your own name in vendor.toml before you share a plugin: DAWs show it as the maker.",
        )]
    } else {
        vec![good("vendor.toml has your details")]
    }
}

fn first_lines(command: &mut Command) -> Vec<String> {
    crate::run::capture(command)
        .map(|captured| captured.text.lines().map(|line| line.trim().to_owned()).collect())
        .unwrap_or_default()
}
