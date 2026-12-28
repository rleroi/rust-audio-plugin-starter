//! Running other programs, and telling the user what is going on.

use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `cargo`, the same one that is running this tool.
pub fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo")))
}

/// Make sure a program we start can find `cargo` itself, also when this tool was started
/// with a full path to cargo instead of through the `PATH`.
pub fn with_cargo_on_path(command: &mut Command) -> &mut Command {
    let cargo_folder = std::env::var_os("CARGO")
        .map(PathBuf::from)
        .and_then(|cargo| cargo.parent().map(Path::to_path_buf));
    let Some(cargo_folder) = cargo_folder else { return command };
    let existing = std::env::var_os("PATH").unwrap_or_default();
    let folders = std::iter::once(cargo_folder).chain(std::env::split_paths(&existing));
    match std::env::join_paths(folders) {
        Ok(path) => command.env("PATH", path),
        Err(_) => command,
    }
}

/// Announce the next step.
pub fn step(text: impl AsRef<str>) {
    println!("\n==> {}", text.as_ref());
}

/// A line of detail below a step.
pub fn note(text: impl AsRef<str>) {
    println!("    {}", text.as_ref());
}

/// Run a command with its output on screen. An error if it cannot start or reports failure.
pub fn run(command: &mut Command) -> Result<()> {
    let status =
        command.status().with_context(|| format!("could not start {}", describe(command)))?;
    if !status.success() {
        bail!("{} failed ({status})", describe(command));
    }
    Ok(())
}

/// Run a command quietly. `true` if it ran and reported success.
pub fn succeeds(command: &mut Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// What a finished command printed, and whether it reported success.
pub struct Captured {
    pub success: bool,
    /// Standard output followed by standard error.
    pub text: String,
}

/// Run a command and keep what it prints instead of showing it.
pub fn capture(command: &mut Command) -> Result<Captured> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("could not start {}", describe(command)))?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(Captured { success: output.status.success(), text })
}

/// The first line a command prints, if it runs. For `--version` questions.
pub fn first_line(command: &mut Command) -> Option<String> {
    let captured = capture(command).ok()?;
    if !captured.success {
        return None;
    }
    captured.text.lines().next().map(|line| line.trim().to_owned())
}

/// Where a program is, if it is on the `PATH`.
pub fn find_on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|directory| directory.join(executable_name(program)))
        .find(|candidate| candidate.is_file())
}

/// `name` on Linux and macOS, `name.exe` on Windows.
pub fn executable_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// A command as you would type it, for messages.
pub fn describe(command: &Command) -> String {
    let mut text = display_name(Path::new(command.get_program()));
    for argument in command.get_args() {
        text.push(' ');
        text.push_str(&argument.to_string_lossy());
    }
    format!("`{text}`")
}

fn display_name(program: &Path) -> String {
    program.file_stem().unwrap_or(program.as_os_str()).to_string_lossy().into_owned()
}

/// Text without the colour codes that terminal programs put in.
pub fn without_colors(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character == '\u{1b}' {
            // An escape sequence: ESC [ ... letter
            for next in characters.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            plain.push(character);
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_codes_are_removed() {
        assert_eq!(without_colors("\u{1b}[1;32m33\u{1b}[0m passed"), "33 passed");
        assert_eq!(without_colors("plain"), "plain");
    }

    #[test]
    fn commands_are_described_as_typed() {
        let mut command = Command::new("/usr/bin/cargo");
        command.args(["build", "-p", "gain"]);
        assert_eq!(describe(&command), "`cargo build -p gain`");
    }
}
