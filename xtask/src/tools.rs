//! The extra tools this workspace uses, pinned to exact versions and kept in `target/tools`
//! so nothing is installed system-wide.
//!
//! - **pluginval** loads a VST3 plugin the way a DAW would and tries hard to break it.
//! - **clap-validator** does the same for CLAP plugins.
//! - **cargo-deny** checks the licences of all dependencies.

use crate::install::System;
use crate::run::{cargo, executable_name, find_on_path, note, run, step};
use crate::workspace::Workspace;
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PLUGINVAL_VERSION: &str = "1.0.4";
pub const CLAP_VALIDATOR_VERSION: &str = "0.4.1";
pub const CARGO_DENY_VERSION: &str = "0.22.3";

const CLAP_VALIDATOR_REPOSITORY: &str = "https://github.com/free-audio/clap-validator";
/// `cargo install` cannot know that nobody has to type the name of these tools.
const PATH_WARNING: &str =
    "(Ignore the warning about your PATH above: `cargo xtask` finds this tool by itself.)";

/// One pluginval download.
struct Download {
    file: &'static str,
    /// SHA-256 of the file. A download that does not match is not used.
    sha256: &'static str,
    /// The program inside the archive.
    program: &'static str,
}

fn pluginval_download(system: System) -> Download {
    match system {
        System::MacOs => Download {
            file: "pluginval_macOS.zip",
            sha256: "3c4c533bda0c5059eea3ddaea752d757ee2025041f0f47e6bcb0e87f6082b29f",
            program: "pluginval.app/Contents/MacOS/pluginval",
        },
        System::Windows => Download {
            file: "pluginval_Windows.zip",
            sha256: "c08e61ce3b96db41636f8ec7e76f4c7e2c13ebdac7fa1b5a1f52b4f32ec715ab",
            program: "pluginval.exe",
        },
        System::Linux => Download {
            file: "pluginval_Linux.zip",
            sha256: "c01c49d8063965c4c2dea8324468336768f5c9139e0b1caebde14c2400b55352",
            program: "pluginval",
        },
    }
}

fn pluginval_dir(ws: &Workspace) -> PathBuf {
    ws.tools_dir().join(format!("pluginval-{PLUGINVAL_VERSION}"))
}

/// Where pluginval is, if `cargo xtask setup` has fetched it.
pub fn pluginval(ws: &Workspace) -> Option<PathBuf> {
    let program = pluginval_dir(ws).join(pluginval_download(System::current()).program);
    program.is_file().then_some(program)
}

/// Where clap-validator is, if `cargo xtask setup` has built it.
pub fn clap_validator(ws: &Workspace) -> Option<PathBuf> {
    let program = clap_validator_dir(ws).join("bin").join(executable_name("clap-validator"));
    program.is_file().then_some(program)
}

fn clap_validator_dir(ws: &Workspace) -> PathBuf {
    ws.tools_dir().join(format!("clap-validator-{CLAP_VALIDATOR_VERSION}"))
}

/// Where cargo-deny is: the copy in `target/tools`, or one you installed yourself.
pub fn cargo_deny(ws: &Workspace) -> Option<PathBuf> {
    let ours = cargo_deny_dir(ws).join("bin").join(executable_name("cargo-deny"));
    if ours.is_file() { Some(ours) } else { find_on_path("cargo-deny") }
}

fn cargo_deny_dir(ws: &Workspace) -> PathBuf {
    ws.tools_dir().join(format!("cargo-deny-{CARGO_DENY_VERSION}"))
}

/// Fetch every tool that is not there yet.
pub fn setup(ws: &Workspace) -> Result<()> {
    step(format!("pluginval {PLUGINVAL_VERSION}"));
    match pluginval(ws) {
        Some(path) => note(format!("already here: {}", path.display())),
        None => fetch_pluginval(ws)?,
    }

    step(format!("clap-validator {CLAP_VALIDATOR_VERSION}"));
    match clap_validator(ws) {
        Some(path) => note(format!("already here: {}", path.display())),
        None => {
            note("building from source, this takes a few minutes...");
            let mut command = cargo();
            command
                .args(["install", "--locked", "--git", CLAP_VALIDATOR_REPOSITORY, "--tag"])
                .arg(CLAP_VALIDATOR_VERSION)
                .arg("--root")
                .arg(clap_validator_dir(ws));
            run(&mut command)?;
            note(PATH_WARNING);
        }
    }

    step(format!("cargo-deny {CARGO_DENY_VERSION}"));
    match cargo_deny(ws) {
        Some(path) => note(format!("already here: {}", path.display())),
        None => {
            note("building from source, this takes a few minutes...");
            let mut command = cargo();
            command
                .args(["install", "--locked", "cargo-deny", "--version", CARGO_DENY_VERSION])
                .arg("--root")
                .arg(cargo_deny_dir(ws));
            run(&mut command)?;
            note(PATH_WARNING);
        }
    }

    step("Done");
    note("Try it: cargo xtask validate gain");
    Ok(())
}

fn fetch_pluginval(ws: &Workspace) -> Result<()> {
    let download = pluginval_download(System::current());
    let directory = pluginval_dir(ws);
    fs::create_dir_all(&directory)?;
    let archive = directory.join(download.file);
    let url = format!(
        "https://github.com/Tracktion/pluginval/releases/download/v{PLUGINVAL_VERSION}/{}",
        download.file
    );

    note(format!("downloading {url}"));
    if find_on_path("curl").is_none() {
        bail!(
            "`curl` is needed for the download and was not found.\nInstall curl, or download \
             the file yourself and save it as {}, then run this command again.",
            archive.display()
        );
    }
    if !archive.is_file() {
        let mut curl = Command::new("curl");
        curl.args(["--silent", "--show-error", "--location", "--fail", "--output"])
            .arg(&archive)
            .arg(&url);
        run(&mut curl).context("the download failed")?;
    }

    // Never run a downloaded program that is not exactly the one this template was tested with.
    let found = sha256_of(&archive)?;
    if found != download.sha256 {
        let _ = fs::remove_file(&archive);
        bail!(
            "the downloaded file is not the expected one, so it was deleted.\n  expected \
             SHA-256 {}\n  found    SHA-256 {found}\nTry again; if it keeps happening, the \
             release may have been changed. Do not use it without checking why.",
            download.sha256
        );
    }
    note("checksum matches");

    let file = fs::File::open(&archive)?;
    zip::ZipArchive::new(file)
        .and_then(|mut zip| zip.extract(&directory))
        .with_context(|| format!("could not unpack {}", archive.display()))?;
    let program = directory.join(download.program);
    make_executable(&program)?;
    note(format!("installed: {}", program.display()));
    Ok(())
}

fn sha256_of(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
    Ok(Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(permissions.mode() | 0o755);
    fs::set_permissions(path, permissions)?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_are_computed_as_lowercase_hex() {
        let file = std::env::temp_dir().join(format!("xtask-sha-{}", std::process::id()));
        fs::write(&file, "abc").unwrap();
        assert_eq!(
            sha256_of(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn every_system_has_a_pinned_download() {
        for system in [System::MacOs, System::Windows, System::Linux] {
            let download = pluginval_download(system);
            assert_eq!(download.sha256.len(), 64);
            assert!(download.file.ends_with(".zip"));
        }
    }
}
