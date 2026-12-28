//! What is in this workspace: where it is, and which plugins it has.

use anyhow::{Context, Result, bail};
use cargo_metadata::{CrateType, DependencyKind, MetadataCommand};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The workspace this tool belongs to.
#[derive(Debug)]
pub struct Workspace {
    pub root: PathBuf,
    /// Where Cargo puts what it builds (`target/`).
    pub target_dir: PathBuf,
    pub plugins: Vec<Plugin>,
    /// For every crate in the workspace, the crates it is built from (its direct dependencies,
    /// without those that only its tests use).
    pub dependencies: BTreeMap<String, Vec<String>>,
}

/// One plugin crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    /// The Cargo package name: what you type on the command line.
    pub package: String,
    /// The name of the bundles and what the DAW shows, from `bundler.toml`.
    pub name: String,
    /// The crate's folder.
    pub dir: PathBuf,
    pub group: Group,
    /// Can it be built as an app of its own (does it have a `standalone` feature)?
    pub standalone: bool,
    /// The version from its `Cargo.toml`.
    pub version: String,
}

/// Which folder of the workspace a plugin lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// `plugins/`: yours.
    Own,
    /// `examples/`: the reference plugins.
    Example,
    /// `templates/`: what `cargo xtask new` copies.
    Template,
    Other,
}

impl Group {
    fn of(relative_dir: &Path) -> Self {
        match relative_dir.components().next().and_then(|part| part.as_os_str().to_str()) {
            Some("plugins") => Group::Own,
            Some("examples") => Group::Example,
            Some("templates") => Group::Template,
            _ => Group::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Group::Own => "plugins/",
            Group::Example => "examples/",
            Group::Template => "templates/",
            Group::Other => "elsewhere",
        }
    }
}

/// One entry of `bundler.toml`.
#[derive(Debug, Deserialize)]
struct BundlerEntry {
    name: Option<String>,
}

impl Workspace {
    /// Find the workspace and look at what is in it.
    pub fn load() -> Result<Self> {
        // This tool lives in `<workspace>/xtask`.
        let xtask_dir = std::env::var_os("CARGO_MANIFEST_DIR")
            .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from);
        let manifest = xtask_dir.join("..").join("Cargo.toml");
        let metadata = MetadataCommand::new()
            .manifest_path(&manifest)
            .no_deps()
            .exec()
            .context("could not read the workspace (is `cargo metadata` working?)")?;

        let root = metadata.workspace_root.clone().into_std_path_buf();
        let names = bundle_names(&root)?;

        let mut plugins = Vec::new();
        let mut dependencies = BTreeMap::new();
        for package in metadata.workspace_packages() {
            // What the crate itself is built from. What only its tests use does not count.
            let built_from = package
                .dependencies
                .iter()
                .filter(|dependency| dependency.kind != DependencyKind::Development)
                .map(|dependency| dependency.name.clone())
                .collect();
            dependencies.insert(package.name.to_string(), built_from);
            let is_plugin = package
                .targets
                .iter()
                .any(|target| target.crate_types.contains(&CrateType::CDyLib));
            if !is_plugin {
                continue;
            }
            let dir = package
                .manifest_path
                .parent()
                .map(|dir| dir.as_std_path().to_path_buf())
                .unwrap_or_default();
            let package_name = package.name.to_string();
            plugins.push(Plugin {
                name: names.get(&package_name).cloned().unwrap_or_else(|| package_name.clone()),
                group: Group::of(dir.strip_prefix(&root).unwrap_or(&dir)),
                standalone: package.features.contains_key("standalone"),
                version: package.version.to_string(),
                package: package_name,
                dir,
            });
        }
        plugins.sort_by(|a, b| (a.group as u8, &a.package).cmp(&(b.group as u8, &b.package)));

        let target_dir = metadata.target_directory.clone().into_std_path_buf();
        Ok(Self { root, target_dir, plugins, dependencies })
    }

    /// Work out which plugins a command is about.
    ///
    /// - names given: those;
    /// - `--all`: everything in `plugins/` and `examples/`;
    /// - neither: your own plugins (`plugins/`), if there are any.
    pub fn select(&self, names: &[String], all: bool) -> Result<Vec<&Plugin>> {
        if !names.is_empty() {
            return names.iter().map(|name| self.plugin(name)).collect();
        }
        let wanted: &[Group] = if all { &[Group::Own, Group::Example] } else { &[Group::Own] };
        let selected: Vec<&Plugin> =
            self.plugins.iter().filter(|plugin| wanted.contains(&plugin.group)).collect();
        if selected.is_empty() {
            bail!(
                "which plugin? Name one or more, or use `--all` for every plugin.\n\n{}",
                self.listing()
            );
        }
        Ok(selected)
    }

    /// The plugin with this package name.
    pub fn plugin(&self, name: &str) -> Result<&Plugin> {
        self.plugins.iter().find(|plugin| plugin.package == name).with_context(|| {
            format!("there is no plugin called `{name}` in this workspace.\n\n{}", self.listing())
        })
    }

    /// A table of all plugins, for messages and `cargo xtask list`.
    pub fn listing(&self) -> String {
        if self.plugins.is_empty() {
            return "There are no plugins in this workspace yet. Create one with \
                    `cargo xtask new <name>`."
                .to_owned();
        }
        let width = self.plugins.iter().map(|plugin| plugin.package.len()).max().unwrap_or(0);
        let mut text = String::from("Plugins in this workspace:\n");
        for plugin in &self.plugins {
            text.push_str(&format!(
                "  {:<width$}  {:<11} \"{}\"\n",
                plugin.package,
                plugin.group.label(),
                plugin.name
            ));
        }
        text
    }

    /// Where bundles are put: `target/bundled`.
    pub fn bundled_dir(&self) -> PathBuf {
        self.target_dir.join("bundled")
    }

    /// Where downloaded tools are kept: `target/tools`.
    pub fn tools_dir(&self) -> PathBuf {
        self.target_dir.join("tools")
    }
}

impl Plugin {
    /// The file names of this plugin's bundles.
    pub fn vst3_file_name(&self) -> String {
        format!("{}.vst3", self.name)
    }

    pub fn clap_file_name(&self) -> String {
        format!("{}.clap", self.name)
    }
}

/// The display names from `bundler.toml`: package name -> bundle name.
fn bundle_names(root: &Path) -> Result<BTreeMap<String, String>> {
    let path = root.join("bundler.toml");
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("could not read {}", path.display()))?;
    let entries: BTreeMap<String, BundlerEntry> =
        toml::from_str(&text).with_context(|| format!("could not parse {}", path.display()))?;
    Ok(entries
        .into_iter()
        .filter_map(|(package, entry)| entry.name.map(|name| (package, name)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(package: &str, group: Group) -> Plugin {
        Plugin {
            package: package.to_owned(),
            name: format!("Starter {package}"),
            dir: PathBuf::new(),
            group,
            standalone: true,
            version: "0.1.0".to_owned(),
        }
    }

    fn workspace(plugins: Vec<Plugin>) -> Workspace {
        Workspace {
            root: PathBuf::new(),
            target_dir: PathBuf::from("target"),
            plugins,
            dependencies: BTreeMap::new(),
        }
    }

    fn names(selected: Vec<&Plugin>) -> Vec<&str> {
        selected.iter().map(|plugin| plugin.package.as_str()).collect()
    }

    #[test]
    fn selection_follows_names_then_all_then_your_own_plugins() {
        let ws = workspace(vec![
            plugin("mine", Group::Own),
            plugin("gain", Group::Example),
            plugin("effect-template", Group::Template),
        ]);
        let none: [String; 0] = [];

        assert_eq!(names(ws.select(&["gain".to_owned()], false).unwrap()), ["gain"]);
        assert_eq!(names(ws.select(&none, true).unwrap()), ["mine", "gain"]);
        assert_eq!(names(ws.select(&none, false).unwrap()), ["mine"]);
        // Templates only when asked for by name.
        let template = ws.select(&["effect-template".to_owned()], false).unwrap();
        assert_eq!(names(template), ["effect-template"]);
    }

    #[test]
    fn an_unknown_or_missing_name_lists_what_there_is() {
        let ws = workspace(vec![plugin("gain", Group::Example)]);
        let none: [String; 0] = [];

        let unknown = ws.select(&["gian".to_owned()], false).unwrap_err().to_string();
        assert!(unknown.contains("no plugin called `gian`"), "{unknown}");
        assert!(unknown.contains("gain"), "{unknown}");

        // No plugins of your own yet, and no name given.
        let missing = ws.select(&none, false).unwrap_err().to_string();
        assert!(missing.contains("which plugin?"), "{missing}");
    }

    #[test]
    fn groups_come_from_the_top_level_folder() {
        assert_eq!(Group::of(Path::new("plugins/mine")), Group::Own);
        assert_eq!(Group::of(Path::new("examples/gain")), Group::Example);
        assert_eq!(Group::of(Path::new("templates/effect")), Group::Template);
        assert_eq!(Group::of(Path::new("crates/dsp-kit")), Group::Other);
    }

    #[test]
    fn this_workspace_loads_and_contains_the_gain_example() {
        let ws = Workspace::load().unwrap();
        let gain = ws.plugin("gain").unwrap();
        assert_eq!(gain.name, "Starter Gain");
        assert_eq!(gain.group, Group::Example);
        assert!(gain.standalone);
        assert!(ws.root.join("Cargo.toml").exists());
    }
}
