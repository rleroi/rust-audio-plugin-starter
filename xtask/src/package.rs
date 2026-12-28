//! `cargo xtask package`: installers and archives to give to other people.
//!
//! | System | What is made in `target/dist` |
//! |---|---|
//! | macOS | a `.pkg` installer and a `.zip` |
//! | Windows | a setup `.exe` (when Inno Setup is installed) and a `.zip` |
//! | Linux | a `.tar.gz` with an `install.sh` |
//!
//! Signing happens only when the environment says how (see `book/src/shipping.md`):
//! without it, everything is built unsigned.

use crate::bundle;
use crate::install::{System, copy_replacing, remove};
use crate::run::{capture, find_on_path, note, run, step};
use crate::workspace::{Plugin, Workspace};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// What the installer is called. Without it: the name of the plugin, if it is only one.
    pub name: Option<String>,
    /// macOS: for both Apple Silicon and Intel.
    pub universal: bool,
    /// Use the bundles that are in `target/bundled` instead of building them.
    pub no_build: bool,
}

/// The part of `vendor.toml` an installer needs.
#[derive(Debug, Deserialize)]
struct Vendor {
    name: String,
    url: String,
    clap_id_prefix: String,
}

/// What is being packaged, in the spellings the different tools want.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Product {
    /// `My Plugin`: for people.
    name: String,
    /// `My-Plugin`: for file names.
    slug: String,
    version: String,
    /// `macos-universal`, `windows-x64`, ...
    platform: String,
}

impl Product {
    /// `My-Plugin-1.0.0-macos-arm64`: the start of every file name.
    fn file_stem(&self) -> String {
        format!("{}-{}-{}", self.slug, self.version, self.platform)
    }
}

/// Signing settings, from the environment. Empty values count as not set.
fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.trim().is_empty())
}

/// Build `plugins` and wrap them up for the system this runs on.
pub fn package(ws: &Workspace, plugins: &[&Plugin], options: &Options) -> Result<()> {
    let system = System::current();
    let product = product(plugins, options, system)?;
    let vendor_file = ws.root.join("vendor.toml");
    let vendor: Vendor = toml::from_str(
        &fs::read_to_string(&vendor_file)
            .with_context(|| format!("could not read {}", vendor_file.display()))?,
    )
    .with_context(|| format!("could not parse {}", vendor_file.display()))?;

    if !options.no_build {
        let build = bundle::Options { universal: options.universal, ..bundle::Options::default() };
        bundle::bundle(ws, plugins, build)?;
    }

    // A folder with exactly what goes to the user: `VST3/` and `CLAP/` with the bundles.
    let dist = ws.target_dir.join("dist");
    let stage = dist.join("stage").join(product.file_stem());
    remove(&stage)?;
    step(format!("Collecting {}", product.name));
    for plugin in plugins {
        for (folder, file) in [("VST3", plugin.vst3_file_name()), ("CLAP", plugin.clap_file_name())]
        {
            let bundle = ws.bundled_dir().join(&file);
            if !bundle.exists() {
                bail!("{} is missing: build it with `cargo xtask bundle`", bundle.display());
            }
            copy_replacing(&bundle, &stage.join(folder).join(&file))?;
        }
    }

    let made = match system {
        System::MacOs => package_macos(&dist, &stage, &product, &vendor)?,
        System::Windows => package_windows(&dist, &stage, &product, &vendor)?,
        System::Linux => package_linux(&dist, &stage, &product)?,
    };

    step("Done");
    for file in made {
        note(file.display().to_string());
    }
    Ok(())
}

fn product(plugins: &[&Plugin], options: &Options, system: System) -> Result<Product> {
    let name = match (&options.name, plugins) {
        (Some(name), _) => name.trim().to_owned(),
        (None, [plugin]) => plugin.name.clone(),
        (None, _) => bail!(
            "several plugins go into one installer: say what to call it with `--name \"My Plugins\"`"
        ),
    };
    let slug = slug(&name);
    if slug.is_empty() {
        bail!("`{name}` has no letters or digits to make a file name from");
    }
    let version = plugins.first().map(|plugin| plugin.version.clone()).unwrap_or_default();
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    };
    let platform = match system {
        System::MacOs if options.universal => "macos-universal".to_owned(),
        System::MacOs => format!("macos-{arch}"),
        System::Windows => format!("windows-{arch}"),
        System::Linux => format!("linux-{arch}"),
    };
    Ok(Product { name, slug, version, platform })
}

/// A name that is safe in file names and identifiers: letters, digits and dashes.
fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_owned()
}

/// Every file below `folder`, with its path relative to `folder`.
fn files_in(folder: &Path) -> Result<Vec<(PathBuf, PathBuf)>> {
    fn walk(root: &Path, folder: &Path, found: &mut Vec<(PathBuf, PathBuf)>) -> Result<()> {
        let mut entries: Vec<_> = fs::read_dir(folder)?.collect::<std::io::Result<_>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            if fs::metadata(&path)?.is_dir() {
                walk(root, &path, found)?;
            } else {
                let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                found.push((path, relative));
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    walk(folder, folder, &mut found)
        .with_context(|| format!("could not read {}", folder.display()))?;
    Ok(found)
}

// --- macOS ------------------------------------------------------------------------------------

fn package_macos(
    dist: &Path,
    stage: &Path,
    product: &Product,
    vendor: &Vendor,
) -> Result<Vec<PathBuf>> {
    let bundles: Vec<PathBuf> = ["VST3", "CLAP"]
        .iter()
        .flat_map(|folder| fs::read_dir(stage.join(folder)).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .collect();

    // Signing the plugins themselves ("Developer ID Application").
    match setting("MACOS_APP_IDENTITY") {
        Some(identity) => {
            step("Signing the plugins");
            for bundle in &bundles {
                run(Command::new("codesign")
                    .args(["--force", "--timestamp", "--options", "runtime", "--sign", &identity])
                    .arg(bundle))?;
            }
        }
        None => note(
            "Not signed (MACOS_APP_IDENTITY is not set): fine on this Mac, but macOS will refuse \
             to load them after a download",
        ),
    }

    step("Making the archive");
    let archive = dist.join(format!("{}.zip", product.file_stem()));
    remove(&archive)?;
    // Without the extended attributes of this computer's file system: they would show up as
    // `._` files on other systems. A signature is not among them: it is inside the bundle.
    run(Command::new("ditto")
        .args(["-c", "-k", "--norsrc", "--noextattr"])
        .arg(stage)
        .arg(&archive))?;

    step("Making the installer");
    // The installer copies this folder onto the disk as it is.
    let root = dist.join("stage").join(format!("{}-pkgroot", product.file_stem()));
    remove(&root)?;
    for folder in ["VST3", "CLAP"] {
        copy_replacing(&stage.join(folder), &root.join("Library/Audio/Plug-Ins").join(folder))?;
    }
    // Same as for the archive: no attributes of this computer's file system. (macOS keeps one
    // of its own, `com.apple.provenance`, which shows as `._` entries in the package listing.
    // The installer turns those back into attributes, not into files.)
    let _ = capture(Command::new("xattr").arg("-cr").arg(&root));
    // Two things the installer does by default that plugins do not want: putting a bundle
    // where it finds an older copy of it, anywhere on the disk ("relocatable"), and refusing
    // to replace a newer version by an older one.
    let components = dist.join("stage").join(format!("{}-components.plist", product.file_stem()));
    run(Command::new("pkgbuild").arg("--analyze").arg("--root").arg(&root).arg(&components))?;
    for index in 0..bundles.len() {
        for key in ["BundleIsRelocatable", "BundleIsVersionChecked"] {
            // `Set` changes a key that is there, `Add` makes one that is not.
            let edit = |action: String| {
                capture(
                    Command::new("/usr/libexec/PlistBuddy").args(["-c", &action]).arg(&components),
                )
            };
            if !edit(format!("Set :{index}:{key} false"))?.success {
                edit(format!("Add :{index}:{key} bool false"))?;
            }
        }
    }

    let installer = dist.join(format!("{}.pkg", product.file_stem()));
    remove(&installer)?;
    let mut pkgbuild = Command::new("pkgbuild");
    pkgbuild
        .arg("--root")
        .arg(&root)
        .arg("--component-plist")
        .arg(&components)
        .args([
            "--identifier",
            &format!("{}.{}.pkg", vendor.clap_id_prefix, product.slug.to_lowercase()),
        ])
        .args(["--version", &product.version])
        .args(["--install-location", "/"]);
    let installer_identity = setting("MACOS_INSTALLER_IDENTITY");
    match &installer_identity {
        Some(identity) => {
            pkgbuild.args(["--sign", identity, "--timestamp"]);
        }
        None => note("The installer is not signed (MACOS_INSTALLER_IDENTITY is not set)"),
    }
    run(pkgbuild.arg(&installer))?;

    // Notarization: Apple checks the installer and hands back a ticket that is attached to it.
    let account = (setting("APPLE_ID"), setting("APPLE_TEAM_ID"), setting("APPLE_APP_PASSWORD"));
    match (installer_identity, account) {
        (Some(_), (Some(apple_id), Some(team), Some(password))) => {
            step("Notarizing the installer (this can take a few minutes)");
            run(Command::new("xcrun")
                .args(["notarytool", "submit"])
                .arg(&installer)
                .args(["--apple-id", &apple_id, "--team-id", &team, "--password", &password])
                .arg("--wait"))?;
            run(Command::new("xcrun").args(["stapler", "staple"]).arg(&installer))?;
        }
        (Some(_), _) => note(
            "Not notarized: set APPLE_ID, APPLE_TEAM_ID and APPLE_APP_PASSWORD to have Apple \
             check the installer",
        ),
        (None, _) => {}
    }
    Ok(vec![installer, archive])
}

// --- Windows ----------------------------------------------------------------------------------

fn package_windows(
    dist: &Path,
    stage: &Path,
    product: &Product,
    vendor: &Vendor,
) -> Result<Vec<PathBuf>> {
    let sign = setting("WINDOWS_SIGN_COMMAND");
    match &sign {
        Some(command) => {
            step("Signing the plugins");
            for (file, _) in files_in(stage)? {
                // The plugin itself is the file inside the bundle that ends in .vst3 or .clap.
                let is_binary = file
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| matches!(extension, "vst3" | "clap"));
                if is_binary {
                    sign_on_windows(command, &file)?;
                }
            }
        }
        None => note(
            "Not signed (WINDOWS_SIGN_COMMAND is not set): Windows will warn about the installer",
        ),
    }

    step("Making the archive");
    let archive = dist.join(format!("{}.zip", product.file_stem()));
    remove(&archive)?;
    zip_folder(stage, &archive)?;
    let mut made = vec![archive];

    let compiler = find_on_path("iscc").or_else(|| {
        [r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe", r"C:\Program Files\Inno Setup 6\ISCC.exe"]
            .iter()
            .map(PathBuf::from)
            .find(|path| path.exists())
    });
    let Some(compiler) = compiler else {
        note(
            "No installer: Inno Setup is not installed (https://jrsoftware.org/isinfo.php, or \
             `winget install JRSoftware.InnoSetup`)",
        );
        return Ok(made);
    };

    step("Making the installer");
    let script = dist.join("stage").join(format!("{}.iss", product.file_stem()));
    fs::write(&script, inno_setup_script(product, vendor, stage, dist))
        .with_context(|| format!("could not write {}", script.display()))?;
    run(Command::new(compiler).arg("/Q").arg(&script))?;
    let installer = dist.join(format!("{}-setup.exe", product.file_stem()));
    if let Some(command) = &sign {
        sign_on_windows(command, &installer)?;
    }
    made.insert(0, installer);
    Ok(made)
}

/// Run the user's signing command, with `{file}` replaced by the file to sign.
fn sign_on_windows(command: &str, file: &Path) -> Result<()> {
    let line = command.replace("{file}", &file.display().to_string());
    run(Command::new("cmd").arg("/C").arg(line))
}

/// The recipe for Inno Setup: what the installer is called and where each file goes.
fn inno_setup_script(product: &Product, vendor: &Vendor, stage: &Path, output: &Path) -> String {
    // Inno Setup reads `{` as the start of a constant and `"` as the end of a value.
    let text = |value: &str| value.replace('"', "'").replace('{', "{{");
    format!(
        r#"; Written by `cargo xtask package`. Changes here are lost: edit xtask/src/package.rs.
[Setup]
; Windows recognises an installed program by this ID: updates replace the older version.
AppId={id}
AppName={name}
AppVersion={version}
AppPublisher={publisher}
AppPublisherURL={url}
; Plugins go to the folders all hosts know, not to a folder of their own.
CreateAppDir=no
DisableProgramGroupPage=yes
UninstallFilesDir={{commonappdata}}\{publisher_folder}\{slug}\Uninstall
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SourceDir={source}
OutputDir={output}
OutputBaseFilename={stem}-setup

[Types]
Name: "full"; Description: "Everything"
Name: "custom"; Description: "Choose"; Flags: iscustom

[Components]
Name: "vst3"; Description: "VST3 (Ableton Live, FL Studio, Cubase, and most others)"; Types: full custom
Name: "clap"; Description: "CLAP (Bitwig, Reaper, FL Studio, and others)"; Types: full custom

[Files]
Source: "VST3\*"; DestDir: "{{commoncf64}}\VST3"; Components: vst3; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "CLAP\*"; DestDir: "{{commoncf64}}\CLAP"; Components: clap; Flags: ignoreversion recursesubdirs createallsubdirs
"#,
        id = text(&format!("{}.{}", vendor.clap_id_prefix, product.slug.to_lowercase())),
        name = text(&product.name),
        version = text(&product.version),
        publisher = text(&vendor.name),
        url = text(&vendor.url),
        publisher_folder = slug(&vendor.name),
        slug = product.slug,
        source = stage.display(),
        output = output.display(),
        stem = product.file_stem(),
    )
}

/// Put everything in `folder` into a new zip file.
fn zip_folder(folder: &Path, archive: &Path) -> Result<()> {
    let file = fs::File::create(archive)
        .with_context(|| format!("could not create {}", archive.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (path, relative) in files_in(folder)? {
        // Zip files use forward slashes on every system.
        let name: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        zip.start_file(name.join("/"), options)?;
        zip.write_all(&fs::read(&path)?)?;
    }
    zip.finish()?;
    Ok(())
}

// --- Linux ------------------------------------------------------------------------------------

fn package_linux(dist: &Path, stage: &Path, product: &Product) -> Result<Vec<PathBuf>> {
    let script = stage.join("install.sh");
    fs::write(&script, install_script(product))
        .with_context(|| format!("could not write {}", script.display()))?;
    // The script must be runnable after unpacking.
    run(Command::new("chmod").arg("+x").arg(&script))?;

    step("Making the archive");
    let archive = dist.join(format!("{}.tar.gz", product.file_stem()));
    remove(&archive)?;
    let parent = stage.parent().context("the staging folder has no parent")?;
    run(Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(parent)
        .arg(product.file_stem()))?;
    Ok(vec![archive])
}

/// The `install.sh` that goes into the Linux archive.
fn install_script(product: &Product) -> String {
    format!(
        r#"#!/bin/sh
# Installs {name} {version} for the current user.
# With `--system`: for all users (run it with sudo).
# With `--uninstall`: removes it again.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
vst3="$HOME/.vst3"
clap="$HOME/.clap"
uninstall=no

for argument in "$@"; do
    case "$argument" in
        --system) vst3=/usr/lib/vst3; clap=/usr/lib/clap ;;
        --uninstall) uninstall=yes ;;
        *) echo "usage: $0 [--system] [--uninstall]" >&2; exit 2 ;;
    esac
done

for format in VST3 CLAP; do
    if [ "$format" = VST3 ]; then target="$vst3"; else target="$clap"; fi
    for bundle in "$here/$format"/*; do
        [ -e "$bundle" ] || continue
        name="$(basename "$bundle")"
        rm -rf "${{target:?}}/$name"
        if [ "$uninstall" = no ]; then
            mkdir -p "$target"
            cp -R "$bundle" "$target/"
            echo "installed $target/$name"
        else
            echo "removed $target/$name"
        fi
    done
done

if [ "$uninstall" = no ]; then
    echo "Done. Rescan plugins in your DAW."
fi
"#,
        name = product.name,
        version = product.version,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::Group;

    fn plugin(package: &str, name: &str) -> Plugin {
        Plugin {
            package: package.to_owned(),
            name: name.to_owned(),
            dir: PathBuf::new(),
            group: Group::Own,
            standalone: true,
            version: "1.2.3".to_owned(),
        }
    }

    fn vendor() -> Vendor {
        Vendor {
            name: "Ada & Sons".to_owned(),
            url: "https://example.com".to_owned(),
            clap_id_prefix: "com.ada".to_owned(),
        }
    }

    #[test]
    fn names_become_safe_file_names() {
        assert_eq!(slug("My Plugin"), "My-Plugin");
        assert_eq!(slug("  Fuzz (2000)! "), "Fuzz-2000");
        assert_eq!(slug("Ünï"), "n");
        assert_eq!(slug("***"), "");
    }

    #[test]
    fn one_plugin_names_the_installer_several_need_a_name() -> Result<()> {
        let (fuzz, wah) = (plugin("fuzz", "Space Fuzz"), plugin("wah", "Wah"));
        let one = product(&[&fuzz], &Options::default(), System::Linux)?;
        assert_eq!((one.name.as_str(), one.version.as_str()), ("Space Fuzz", "1.2.3"));
        assert!(one.file_stem().starts_with("Space-Fuzz-1.2.3-linux-"));

        assert!(product(&[&fuzz, &wah], &Options::default(), System::Linux).is_err());
        let named = Options { name: Some("Pedals".to_owned()), universal: true, no_build: false };
        let both = product(&[&fuzz, &wah], &named, System::MacOs)?;
        assert_eq!(both.file_stem(), "Pedals-1.2.3-macos-universal");
        Ok(())
    }

    #[test]
    fn the_windows_installer_puts_plugins_in_the_shared_folders() {
        let product = Product {
            name: "Space \"Fuzz\"".to_owned(),
            slug: "Space-Fuzz".to_owned(),
            version: "1.2.3".to_owned(),
            platform: "windows-x64".to_owned(),
        };
        let script =
            inno_setup_script(&product, &vendor(), Path::new(r"C:\stage"), Path::new(r"C:\dist"));
        assert!(script.contains("AppId=com.ada.space-fuzz\n"));
        assert!(script.contains("AppName=Space 'Fuzz'\n"), "quotes would end the value");
        assert!(script.contains(r#"DestDir: "{commoncf64}\VST3""#));
        assert!(script.contains(r#"DestDir: "{commoncf64}\CLAP""#));
        assert!(
            script.contains(r"UninstallFilesDir={commonappdata}\Ada-Sons\Space-Fuzz\Uninstall")
        );
        assert!(script.contains("OutputBaseFilename=Space-Fuzz-1.2.3-windows-x64-setup\n"));
    }

    #[test]
    fn the_linux_script_is_a_complete_shell_script() {
        let product = Product {
            name: "Space Fuzz".to_owned(),
            slug: "Space-Fuzz".to_owned(),
            version: "1.2.3".to_owned(),
            platform: "linux-x64".to_owned(),
        };
        let script = install_script(&product);
        assert!(script.starts_with("#!/bin/sh\n"));
        assert!(script.contains("Installs Space Fuzz 1.2.3"));
        assert!(script.contains(r#"rm -rf "${target:?}/$name""#), "never `rm -rf /` by accident");
    }

    #[test]
    fn a_zip_holds_every_file_with_forward_slashes() -> Result<()> {
        let folder = std::env::temp_dir().join(format!("xtask-package-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let inner = folder.join("in").join("VST3").join("Fuzz.vst3").join("Contents");
        fs::create_dir_all(&inner)?;
        fs::write(inner.join("Fuzz.vst3"), b"binary")?;
        fs::write(folder.join("in").join("readme.txt"), b"hello")?;

        let archive = folder.join("out.zip");
        zip_folder(&folder.join("in"), &archive)?;
        let mut zip = zip::ZipArchive::new(fs::File::open(&archive)?)?;
        let mut names = Vec::new();
        for name in zip.file_names() {
            names.push(name?.into_owned());
        }
        names.sort();
        assert_eq!(names, ["VST3/Fuzz.vst3/Contents/Fuzz.vst3", "readme.txt"]);
        let mut text = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("readme.txt")?, &mut text)?;
        assert_eq!(text, "hello");
        fs::remove_dir_all(&folder)?;
        Ok(())
    }
}
