//! Copying bundles to where DAWs look for plugins, and removing them again.

use crate::run::{note, step};
use crate::workspace::{Plugin, Workspace};
use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// The folders DAWs scan for plugins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    pub vst3: PathBuf,
    pub clap: PathBuf,
}

/// The operating systems this template supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    MacOs,
    Windows,
    Linux,
}

impl System {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            System::MacOs
        } else if cfg!(target_os = "windows") {
            System::Windows
        } else {
            System::Linux
        }
    }
}

/// The plugin folders of this computer: for the current user, or (`system_wide`) for everyone.
pub fn folders(system_wide: bool) -> Result<Folders> {
    folders_for(System::current(), system_wide, |name| std::env::var_os(name))
}

/// The standard plugin folders, as the VST3 and CLAP specifications define them.
fn folders_for(
    system: System,
    system_wide: bool,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Result<Folders> {
    let folder = |name: &str| {
        variable(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .with_context(|| format!("the environment variable {name} is not set"))
    };
    let base = match (system, system_wide) {
        (System::MacOs, false) => folder("HOME")?.join("Library/Audio/Plug-Ins"),
        (System::MacOs, true) => PathBuf::from("/Library/Audio/Plug-Ins"),
        (System::Windows, false) => folder("LOCALAPPDATA")?.join("Programs").join("Common"),
        (System::Windows, true) => folder("COMMONPROGRAMFILES")?,
        (System::Linux, false) => {
            let home = folder("HOME")?;
            return Ok(Folders { vst3: home.join(".vst3"), clap: home.join(".clap") });
        }
        (System::Linux, true) => {
            return Ok(Folders { vst3: "/usr/lib/vst3".into(), clap: "/usr/lib/clap".into() });
        }
    };
    Ok(Folders { vst3: base.join("VST3"), clap: base.join("CLAP") })
}

/// Copy the bundles of `plugins` from `target/bundled` into the plugin folders.
pub fn install(ws: &Workspace, plugins: &[&Plugin], system_wide: bool) -> Result<()> {
    let folders = folders(system_wide)?;
    step("Installing");
    let mut installed = 0;
    for plugin in plugins {
        for (file_name, folder) in bundles_of(plugin, &folders) {
            let bundle = ws.bundled_dir().join(&file_name);
            if !bundle.exists() {
                continue; // the plugin does not export this format
            }
            copy_replacing(&bundle, &folder.join(&file_name)).with_context(|| {
                format!("could not install {file_name} into {}{}", folder.display(), rights_hint())
            })?;
            note(format!("{file_name}  ->  {}", folder.display()));
            installed += 1;
        }
    }
    if installed == 0 {
        bail!("there was nothing to install: no bundles in {}", ws.bundled_dir().display());
    }
    note("Restart your DAW, or let it rescan its plugins, to pick up the change.");
    Ok(())
}

/// Remove the bundles of `plugins` from the plugin folders.
pub fn uninstall(plugins: &[&Plugin], system_wide: bool) -> Result<()> {
    let folders = folders(system_wide)?;
    step("Uninstalling");
    let mut removed = 0;
    for plugin in plugins {
        for (file_name, folder) in bundles_of(plugin, &folders) {
            let installed = folder.join(&file_name);
            if !installed.exists() {
                continue;
            }
            remove(&installed).with_context(|| {
                format!("could not remove {}{}", installed.display(), rights_hint())
            })?;
            note(format!("removed {}", installed.display()));
            removed += 1;
        }
    }
    if removed == 0 {
        note("Nothing to remove: none of these plugins is installed there.");
    }
    Ok(())
}

/// Each bundle of a plugin, with the folder it belongs in.
fn bundles_of<'a>(plugin: &Plugin, folders: &'a Folders) -> [(String, &'a Path); 2] {
    [
        (plugin.vst3_file_name(), folders.vst3.as_path()),
        (plugin.clap_file_name(), folders.clap.as_path()),
    ]
}

fn rights_hint() -> &'static str {
    ".\nThe folder for all users needs administrator rights: use `sudo` on macOS and Linux, or \
     a terminal started as administrator on Windows. Without `--system` no special rights are \
     needed"
}

/// Copy a file or a whole folder to `to`, replacing what is there.
pub fn copy_replacing(from: &Path, to: &Path) -> Result<()> {
    remove(to)?;
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    if from.is_dir() {
        copy_folder(from, to)
    } else {
        fs::copy(from, to)?;
        Ok(())
    }
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        // `metadata` follows links, so a link is copied as what it points to.
        if fs::metadata(entry.path())?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Delete a file or a folder with everything in it. Fine if it is not there.
pub fn remove(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path)?,
        Ok(_) => fs::remove_file(path)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(name: &str) -> Option<OsString> {
        match name {
            "HOME" => Some("/home/ada".into()),
            "LOCALAPPDATA" => Some(r"C:\Users\ada\AppData\Local".into()),
            "COMMONPROGRAMFILES" => Some(r"C:\Program Files\Common Files".into()),
            _ => None,
        }
    }

    #[test]
    fn plugin_folders_follow_the_standards() {
        let mac = folders_for(System::MacOs, false, environment).unwrap();
        assert_eq!(mac.vst3, Path::new("/home/ada/Library/Audio/Plug-Ins/VST3"));
        assert_eq!(mac.clap, Path::new("/home/ada/Library/Audio/Plug-Ins/CLAP"));
        let mac_all = folders_for(System::MacOs, true, environment).unwrap();
        assert_eq!(mac_all.vst3, Path::new("/Library/Audio/Plug-Ins/VST3"));

        let linux = folders_for(System::Linux, false, environment).unwrap();
        assert_eq!(linux.vst3, Path::new("/home/ada/.vst3"));
        assert_eq!(linux.clap, Path::new("/home/ada/.clap"));

        let windows = folders_for(System::Windows, false, environment).unwrap();
        assert!(windows.vst3.ends_with(Path::new("Programs").join("Common").join("VST3")));
        let windows_all = folders_for(System::Windows, true, environment).unwrap();
        assert!(windows_all.clap.starts_with(r"C:\Program Files\Common Files"));
        assert!(windows_all.clap.ends_with("CLAP"));
    }

    #[test]
    fn a_missing_variable_is_an_error_not_a_strange_folder() {
        let error = folders_for(System::Linux, false, |_| None).unwrap_err().to_string();
        assert!(error.contains("HOME"), "{error}");
    }

    #[test]
    fn bundles_are_copied_whole_and_replace_what_was_there() {
        let scratch = std::env::temp_dir().join(format!("xtask-install-{}", std::process::id()));
        let _ = fs::remove_dir_all(&scratch);
        let bundle = scratch.join("built/Thing.vst3");
        fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        fs::write(bundle.join("Contents/MacOS/Thing"), "new").unwrap();

        // An older install with a file that no longer exists in the new bundle.
        let installed = scratch.join("VST3/Thing.vst3");
        fs::create_dir_all(installed.join("Contents")).unwrap();
        fs::write(installed.join("Contents/leftover"), "old").unwrap();

        copy_replacing(&bundle, &installed).unwrap();
        assert_eq!(fs::read_to_string(installed.join("Contents/MacOS/Thing")).unwrap(), "new");
        assert!(!installed.join("Contents/leftover").exists());

        remove(&installed).unwrap();
        assert!(!installed.exists());
        remove(&installed).unwrap(); // removing nothing is fine

        fs::remove_dir_all(&scratch).unwrap();
    }
}
