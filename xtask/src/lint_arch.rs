//! `cargo xtask lint-arch`: keeps the layers of the architecture apart.
//!
//! The template is built so that the valuable parts of a plugin do not depend on the plugin
//! framework or the GUI:
//!
//! ```text
//! editor.rs -> params.rs <- lib.rs -> dsp.rs -> dsp-kit
//! ```
//!
//! That only stays true if nobody adds an import that crosses a line. The compiler cannot tell
//! (a plugin crate may use all of these crates somewhere), so this check does.

use crate::workspace::Workspace;
use anyhow::{Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

/// A rule for a part of every plugin crate.
struct FileRule {
    /// The file `src/<name>.rs` and everything in the folder `src/<name>/`.
    module: &'static str,
    /// Crates that must not be mentioned there.
    forbidden: &'static [&'static str],
    why: &'static str,
}

const FILE_RULES: &[FileRule] = &[
    FileRule {
        module: "dsp",
        forbidden: &["nice_plug", "nice_plug_egui", "plugin_kit", "ui_kit", "egui"],
        why: "the DSP has to run without a host and without a window, so that it can be \
              tested, measured and reused. Pass what it needs in through its `Settings`.",
    },
    FileRule {
        module: "params",
        forbidden: &["nice_plug_egui", "ui_kit", "egui"],
        why: "parameters are shared with the audio thread and must not depend on the GUI. \
              Drawing belongs in editor.rs.",
    },
];

/// A rule for one of the shared crates.
struct CrateRule {
    name: &'static str,
    /// Crates it must not depend on. A trailing `*` matches every crate that starts so.
    forbidden: &'static [&'static str],
    why: &'static str,
}

const CRATE_RULES: &[CrateRule] = &[
    CrateRule {
        name: "dsp-kit",
        forbidden: &["nice-plug*", "egui*", "ui-kit", "plugin-kit", "test-kit"],
        why: "dsp-kit is plain DSP: no plugin framework, no GUI.",
    },
    CrateRule {
        name: "ui-kit",
        forbidden: &["nice-plug*", "plugin-kit", "dsp-kit", "test-kit"],
        why: "ui-kit only draws: it knows egui and nothing about plugins or audio.",
    },
    CrateRule {
        name: "test-kit",
        forbidden: &["nice-plug*", "egui*", "ui-kit", "plugin-kit"],
        why: "test-kit tests DSP without a host: it only knows dsp-kit.",
    },
];

/// One place where a rule is broken.
#[derive(Debug, PartialEq, Eq)]
struct Violation {
    place: String,
    what: String,
    why: &'static str,
}

pub fn lint_arch(ws: &Workspace) -> Result<()> {
    let mut violations = Vec::new();
    for plugin in &ws.plugins {
        for rule in FILE_RULES {
            for file in module_files(&plugin.dir.join("src"), rule.module) {
                let Ok(source) = fs::read_to_string(&file) else { continue };
                let shown = file.strip_prefix(&ws.root).unwrap_or(&file).display().to_string();
                violations.extend(check_source(&shown, &source, rule));
            }
        }
    }
    for rule in CRATE_RULES {
        let Some(dependencies) = ws.dependencies.get(rule.name) else { continue };
        for dependency in dependencies {
            if rule.forbidden.iter().any(|pattern| matches(pattern, dependency)) {
                violations.push(Violation {
                    place: format!("crates/{}/Cargo.toml", rule.name),
                    what: format!("depends on `{dependency}`"),
                    why: rule.why,
                });
            }
        }
    }

    if violations.is_empty() {
        println!("Architecture check passed: every layer keeps to itself.");
        return Ok(());
    }
    for violation in &violations {
        println!("{}: {}\n    {}\n", violation.place, violation.what, violation.why);
    }
    bail!("{} place(s) break the architecture rules", violations.len());
}

/// `src/<module>.rs` and all Rust files below `src/<module>/`.
fn module_files(src: &Path, module: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let single = src.join(format!("{module}.rs"));
    if single.is_file() {
        files.push(single);
    }
    collect_rust_files(&src.join(module), &mut files);
    files
}

fn collect_rust_files(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// Every line of `source` that mentions a crate the rule forbids. Comments do not count.
fn check_source(file: &str, source: &str, rule: &FileRule) -> Vec<Violation> {
    let mut violations = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let code = line.split("//").next().unwrap_or_default();
        for name in rule.forbidden {
            if mentions(code, name) {
                violations.push(Violation {
                    place: format!("{file}:{}", index + 1),
                    what: format!("uses `{name}` ({})", line.trim()),
                    why: rule.why,
                });
            }
        }
    }
    violations
}

/// Does `code` contain `name` as a whole word (not as part of a longer name)?
fn mentions(code: &str, name: &str) -> bool {
    let is_word = |character: char| character.is_alphanumeric() || character == '_';
    code.match_indices(name).any(|(start, found)| {
        let before = code[..start].chars().next_back();
        let after = code[start + found.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DSP: &FileRule = &FILE_RULES[0];

    #[test]
    fn framework_imports_in_dsp_code_are_found_with_their_line() {
        let source = "use dsp_kit::Processor;\nuse nice_plug::prelude::*;\n";
        let found = check_source("src/dsp.rs", source, DSP);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].place, "src/dsp.rs:2");
        assert!(found[0].what.contains("nice_plug"));
    }

    #[test]
    fn comments_and_longer_names_do_not_count() {
        let source = "// unlike nice_plug, this is plain Rust\n\
                      let regui = 1; // egui\n\
                      let my_egui_free_value = dsp_kit::math::db_to_gain(0.0);\n";
        assert_eq!(check_source("src/dsp.rs", source, DSP), []);
    }

    #[test]
    fn whole_words_only() {
        assert!(mentions("use egui::Ui;", "egui"));
        assert!(mentions("fn draw(ui: &mut egui::Ui)", "egui"));
        assert!(!mentions("use nice_plug_egui::x;", "egui"));
        assert!(!mentions("use nice_plug_egui::x;", "nice_plug"));
        assert!(mentions("use nice_plug_egui::x;", "nice_plug_egui"));
    }

    #[test]
    fn crate_patterns() {
        assert!(matches("nice-plug*", "nice-plug-egui"));
        assert!(matches("nice-plug*", "nice-plug"));
        assert!(!matches("nice-plug", "nice-plug-egui"));
        assert!(!matches("egui*", "dsp-kit"));
    }

    #[test]
    fn this_workspace_follows_its_own_rules() {
        let ws = Workspace::load().unwrap();
        lint_arch(&ws).unwrap();
    }
}
