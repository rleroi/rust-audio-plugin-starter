//! The tools of this workspace: `cargo xtask <command>`.
//!
//! An "xtask" is a small Rust program that lives in the workspace and does the jobs that
//! would otherwise need shell scripts or a Makefile, so they work the same on macOS, Windows
//! and Linux. `cargo xtask` is an alias for running it (see `.cargo/config.toml`).

mod bundle;
mod ci;
mod dev;
mod doctor;
mod install;
mod lint_arch;
mod new;
mod package;
mod run;
mod tools;
mod validate;
mod workspace;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use std::process::ExitCode;
use workspace::Workspace;

#[derive(Parser)]
#[command(
    name = "cargo xtask",
    bin_name = "cargo xtask",
    about = "Build, try out and check the plugins in this workspace.",
    after_help = "Start here:\n  cargo xtask doctor      is this computer ready?\n  cargo xtask new my-plugin   start a plugin of your own\n  cargo xtask dev gain    run the Gain example as an app\n  cargo xtask install gain   put it in your DAW",
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Start a plugin of your own in plugins/, from a template
    New {
        /// What to call it, in lowercase with dashes: `my-plugin`
        name: String,
        /// What kind of plugin to start from
        #[arg(long, value_enum, default_value = "effect")]
        kind: new::Kind,
        /// The name the DAW shows. Without it: the name with capitals, `My Plugin`
        #[arg(long)]
        title: Option<String>,
    },
    /// Run a plugin as an app that restarts whenever you save a file
    Dev {
        /// The plugin to run, for example `gain`
        plugin: String,
        /// An optimized build: slower to compile, needed for heavy DSP
        #[arg(long)]
        release: bool,
        /// Do not play the built-in drum loop into effects
        #[arg(long)]
        no_signal: bool,
        /// Options for the app itself, after `--` (try `-- --help`)
        #[arg(last = true)]
        app_args: Vec<String>,
    },
    /// Build plugins and copy them to where your DAW looks for them
    Install {
        #[command(flatten)]
        selection: Selection,
        #[command(flatten)]
        build: BuildFlags,
        /// Install for all users of this computer (needs administrator rights)
        #[arg(long)]
        system: bool,
    },
    /// Remove plugins from your plugin folders again
    Uninstall {
        #[command(flatten)]
        selection: Selection,
        /// Remove from the folder for all users (needs administrator rights)
        #[arg(long)]
        system: bool,
    },
    /// Build plugins as .vst3 and .clap bundles in target/bundled
    Bundle {
        #[command(flatten)]
        selection: Selection,
        #[command(flatten)]
        build: BuildFlags,
        /// Also build each plugin as an app of its own
        #[arg(long)]
        standalone: bool,
    },
    /// Build installers and archives in target/dist, to give to other people
    Package {
        #[command(flatten)]
        selection: Selection,
        /// What to call the installer. Needed when it holds more than one plugin
        #[arg(long)]
        name: Option<String>,
        /// macOS: for both Apple Silicon and Intel
        #[arg(long)]
        universal: bool,
        /// Use the bundles that are already in target/bundled
        #[arg(long)]
        no_build: bool,
    },
    /// Check plugins the way a DAW would use them (pluginval, clap-validator)
    Validate {
        #[command(flatten)]
        selection: Selection,
        /// How hard pluginval tries, from 1 to 10
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u8).range(1..=10))]
        strictness: u8,
        /// Check the bundles that are already in target/bundled
        #[arg(long)]
        no_build: bool,
    },
    /// Run the tests (of the named plugins, or of everything)
    Test {
        /// Plugins to test. None: the whole workspace
        plugins: Vec<String>,
    },
    /// Compare what plugins sound like with their accepted recordings
    Golden {
        /// Plugins to compare. None: the whole workspace
        plugins: Vec<String>,
        /// Accept what the plugins sound like now as the new recordings
        #[arg(long)]
        update: bool,
    },
    /// Measure how much CPU the DSP of each plugin needs
    Bench {
        #[command(flatten)]
        selection: Selection,
    },
    /// Check that DSP code stays free of plugin-framework and GUI code
    LintArch,
    /// Run every check the CI server runs: format, lints, tests, docs, architecture, licences
    Ci,
    /// Download the validators and other tools into target/tools
    Setup,
    /// Check that this computer has what it takes to build plugins
    Doctor,
    /// List the plugins in this workspace
    List,
}

/// Which plugins a command is about.
#[derive(Args)]
struct Selection {
    /// Plugins by name, for example `gain`. None: your own plugins in plugins/
    plugins: Vec<String>,
    /// Every plugin in plugins/ and examples/
    #[arg(long)]
    all: bool,
}

#[derive(Args)]
struct BuildFlags {
    /// A debug build: slower, but it stops with a message if the audio code allocates memory
    #[arg(long)]
    debug: bool,
    /// macOS: build for Apple Silicon and Intel at once
    #[arg(long)]
    universal: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run_task(cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("\nerror: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run_task(task: Task) -> Result<()> {
    let ws = Workspace::load()?;
    // Everything below may assume it runs in the workspace root.
    std::env::set_current_dir(&ws.root).context("could not enter the workspace folder")?;

    match task {
        Task::New { name, kind, title } => new::new(&ws, &name, kind, title.as_deref()),
        Task::Dev { plugin, release, no_signal, app_args } => {
            dev::dev(&ws, ws.plugin(&plugin)?, &dev::Options { release, no_signal, app_args })
        }
        Task::Install { selection, build, system } => {
            let plugins = ws.select(&selection.plugins, selection.all)?;
            bundle::bundle(&ws, &plugins, build.options(false))?;
            install::install(&ws, &plugins, system)
        }
        Task::Uninstall { selection, system } => {
            install::uninstall(&ws.select(&selection.plugins, selection.all)?, system)
        }
        Task::Bundle { selection, build, standalone } => {
            let plugins = ws.select(&selection.plugins, selection.all)?;
            bundle::bundle(&ws, &plugins, build.options(standalone))
        }
        Task::Package { selection, name, universal, no_build } => {
            let plugins = ws.select(&selection.plugins, selection.all)?;
            package::package(&ws, &plugins, &package::Options { name, universal, no_build })
        }
        Task::Validate { selection, strictness, no_build } => {
            let plugins = ws.select(&selection.plugins, selection.all)?;
            validate::require_tools(&ws)?;
            if !no_build {
                bundle::bundle(&ws, &plugins, bundle::Options::default())?;
            }
            validate::validate(&ws, &plugins, validate::Options { strictness })
        }
        Task::Test { plugins } => ci::test(&named(&ws, &plugins)?),
        Task::Golden { plugins, update } => ci::golden(&ws, &named(&ws, &plugins)?, update),
        Task::Bench { selection } => {
            // Benchmarks are about all plugins unless you name some.
            let all = selection.all || selection.plugins.is_empty();
            ci::bench(&ws.select(&selection.plugins, all)?)
        }
        Task::LintArch => lint_arch::lint_arch(&ws),
        Task::Ci => ci::ci(&ws),
        Task::Setup => tools::setup(&ws),
        Task::Doctor => doctor::doctor(&ws),
        Task::List => {
            print!("{}", ws.listing());
            Ok(())
        }
    }
}

impl BuildFlags {
    fn options(&self, standalone: bool) -> bundle::Options {
        bundle::Options { debug: self.debug, universal: self.universal, standalone }
    }
}

/// The plugins with these names. An empty list stays empty: "the whole workspace".
fn named<'a>(ws: &'a Workspace, names: &[String]) -> Result<Vec<&'a workspace::Plugin>> {
    names.iter().map(|name| ws.plugin(name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_command_line_definition_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn typical_command_lines_parse() {
        for line in [
            "xtask new my-plugin",
            "xtask new my-synth --kind instrument --title My_Synth",
            "xtask new my-arp --kind midi-effect",
            "xtask dev gain",
            "xtask dev gain --release -- --backend jack",
            "xtask install gain delay",
            "xtask install --all --system",
            "xtask uninstall gain",
            "xtask bundle --all --universal --standalone",
            "xtask validate gain --strictness 10",
            "xtask package gain",
            "xtask package gain delay --name Pedals --universal --no-build",
            "xtask test",
            "xtask golden gain --update",
            "xtask bench",
            "xtask lint-arch",
            "xtask ci",
            "xtask setup",
            "xtask doctor",
            "xtask list",
        ] {
            Cli::try_parse_from(line.split(' ')).unwrap_or_else(|error| panic!("{line}: {error}"));
        }
        assert!(Cli::try_parse_from(["xtask", "validate", "gain", "--strictness", "11"]).is_err());
    }
}
