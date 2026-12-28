//! Presets: named settings to choose from, and a bar in the window to do it with.
//!
//! A preset is the complete state of the plugin (every parameter, plus whatever else it
//! saves with a project) in a small JSON file. Two kinds:
//!
//! - **Factory presets** ship inside the plugin. They are files in your plugin's folder that
//!   get built in with `include_str!`.
//! - **User presets** are saved from the preset bar, into a folder per plugin:
//!
//!   | System | Folder |
//!   |---|---|
//!   | macOS | `~/Library/Application Support/<vendor>/<plugin>/Presets` |
//!   | Windows | `%APPDATA%\<vendor>\<plugin>\Presets` |
//!   | Linux | `~/.local/share/<vendor>/<plugin>/Presets` |
//!
//! To make a factory preset: dial in the sound, save it from the preset bar, and copy the
//! file from that folder into your plugin.
//!
//! ```no_run
//! use plugin_kit::Presets;
//!
//! // In `Plugin::editor`, moved into the draw closure:
//! let mut presets = Presets::new("My Plugin")
//!     .with_factory(&[("Init", r#"{ "params": {}, "fields": {} }"#)]);
//!
//! // In the draw function, usually right below the header:
//! # egui::__run_test_ui(|ui| {
//! presets.show(ui);
//! # });
//! ```

use crate::{editor, vendor};
use egui::{ComboBox, Key, RichText, Role, TextEdit, Ui, WidgetInfo};
use nice_plug::prelude::PluginState;
use std::path::{Path, PathBuf};
use ui_kit::Theme;
use ui_kit::theme::{space, text};

/// The presets of one plugin, and the state of its preset bar.
#[derive(Debug)]
pub struct Presets {
    factory: Vec<Preset>,
    user: Vec<Preset>,
    /// Where user presets live. `None` when the system has no place for them.
    folder: Option<PathBuf>,
    /// The name of the preset that was chosen last.
    current: Option<String>,
    /// The name being typed, while the user is saving a preset.
    naming: Option<String>,
    /// What went wrong last, to show in the bar.
    problem: Option<String>,
}

#[derive(Debug, Clone)]
struct Preset {
    name: String,
    state: PluginState,
}

impl Presets {
    /// The presets of the plugin called `plugin_name`. Reads the user's preset folder, so
    /// call it where the editor is created, never on the audio thread.
    pub fn new(plugin_name: &str) -> Self {
        Self::in_folder(user_folder(vendor::NAME, plugin_name))
    }

    /// Like [`new`](Self::new), with the folder for user presets given: for tests, or for a
    /// place of your own choosing.
    pub fn in_folder(folder: Option<PathBuf>) -> Self {
        let mut presets = Self {
            factory: Vec::new(),
            user: Vec::new(),
            folder,
            current: None,
            naming: None,
            problem: None,
        };
        presets.rescan();
        presets
    }

    /// Add presets that ship with the plugin, as `(name, JSON)` pairs:
    /// `("Soft pad", include_str!("../presets/soft-pad.json"))`. A preset whose JSON cannot
    /// be read is left out; [`parse`] in a test of your plugin catches that early.
    #[must_use]
    pub fn with_factory(mut self, presets: &[(&str, &str)]) -> Self {
        for (name, json) in presets {
            if let Some(state) = parse(json) {
                self.factory.push(Preset { name: (*name).to_owned(), state });
            }
        }
        self
    }

    /// The names of all presets: the factory ones first, then the user's, by name.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.all().map(|preset| preset.name.as_str())
    }

    /// The name of the preset that was chosen last, if any.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    fn all(&self) -> impl Iterator<Item = &Preset> {
        self.factory.iter().chain(&self.user)
    }

    /// Read the user's folder again.
    fn rescan(&mut self) {
        self.user = self.folder.as_deref().map(read_folder).unwrap_or_default();
    }

    /// Write `state` to the user's folder under `name`, replacing a preset of that name.
    fn save(&mut self, name: &str, state: &PluginState) -> Result<(), String> {
        let name = clean_name(name).ok_or("Give the preset a name")?;
        let folder = self.folder.clone().ok_or("No folder for presets on this system")?;
        let json = serde_json::to_string_pretty(state).map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(folder.join(format!("{name}.json")), json))
            .map_err(|error| format!("Could not save: {error}"))?;
        self.rescan();
        self.current = Some(name);
        Ok(())
    }

    /// The preset `steps` further in the list than the current one, wrapping around.
    fn neighbour(&self, steps: isize) -> Option<usize> {
        let count = self.all().count() as isize;
        if count == 0 {
            return None;
        }
        let current = self.current.as_deref();
        let index = match self.all().position(|preset| Some(preset.name.as_str()) == current) {
            Some(index) => index as isize + steps,
            // Nothing chosen yet: forwards starts at the first, backwards at the last.
            None if steps > 0 => 0,
            None => -1,
        };
        Some(index.rem_euclid(count) as usize)
    }

    /// Draw the preset bar: previous, next, the list, and "Save as".
    pub fn show(&mut self, ui: &mut Ui) {
        let theme = Theme::of(ui.ctx());
        let host = editor::host(ui);
        // Which preset to load, by its place in the list.
        let mut chosen = None;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            if let Some(name) = &mut self.naming {
                let field = ui
                    .add(TextEdit::singleline(name).desired_width(200.0).hint_text("Preset name"));
                field.request_focus();
                let confirmed = ui.input(|input| input.key_pressed(Key::Enter));
                let cancelled = ui.input(|input| input.key_pressed(Key::Escape));
                let save = ui.button("Save").clicked() || confirmed;
                if ui.button("Cancel").clicked() || cancelled {
                    self.naming = None;
                } else if save {
                    let name = name.clone();
                    // Outside a plugin window (a test, a screenshot) there is nothing to save.
                    let result = match &host {
                        Some(host) => self.save(&name, &host.get_state()),
                        None => Ok(()),
                    };
                    self.problem = result.err();
                    if self.problem.is_none() {
                        self.naming = None;
                    }
                }
            } else {
                if ui.button("<").on_hover_text("Previous preset").clicked() {
                    chosen = self.neighbour(-1);
                }
                let shown = self.current.as_deref().unwrap_or("Presets");
                ComboBox::from_id_salt("plugin-kit-presets")
                    .selected_text(shown)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        let legend = |ui: &mut Ui, title: &str| {
                            ui.label(RichText::new(title).size(text::SMALL).color(theme.ink_soft));
                        };
                        let mut index = 0;
                        for (title, presets) in [("Factory", &self.factory), ("Yours", &self.user)]
                        {
                            if !presets.is_empty() {
                                legend(ui, title);
                            }
                            for preset in presets {
                                let is_current = self.current.as_deref() == Some(&preset.name);
                                if ui.selectable_label(is_current, &preset.name).clicked() {
                                    chosen = Some(index);
                                }
                                index += 1;
                            }
                        }
                        if index == 0 {
                            legend(ui, "No presets yet");
                        }
                    })
                    .response
                    .widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, "Preset"));
                if ui.button(">").on_hover_text("Next preset").clicked() {
                    chosen = self.neighbour(1);
                }
                if ui.button("Save as").clicked() {
                    self.naming = Some(self.current.clone().unwrap_or_default());
                    self.problem = None;
                }
            }
            if let Some(problem) = &self.problem {
                ui.label(RichText::new(problem).size(text::SMALL).color(theme.meter_clip));
            }
        });
        ui.add_space(space::GAP);

        if let Some(preset) = chosen.and_then(|index| self.all().nth(index)).cloned() {
            if let Some(host) = &host {
                host.set_state(preset.state);
            }
            self.current = Some(preset.name);
            self.problem = None;
        }
    }
}

/// Read a preset from JSON. `None` if it is not a preset.
///
/// Use it in a test to make sure the factory presets of your plugin are in order.
pub fn parse(json: &str) -> Option<PluginState> {
    serde_json::from_str(json).ok()
}

/// The ids of the parameters that a preset sets, or `None` if the JSON is not a preset.
///
/// A factory preset should name every parameter of the plugin: a parameter it leaves out
/// keeps whatever value it had, and the preset would sound different every time.
pub fn param_ids(json: &str) -> Option<Vec<String>> {
    parse(json).map(|state| state.params.into_keys().collect())
}

/// The user presets in `folder`, sorted by name. Files that are not presets are skipped.
fn read_folder(folder: &Path) -> Vec<Preset> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut presets: Vec<Preset> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
        .filter_map(|path| {
            let name = path.file_stem()?.to_str()?.to_owned();
            let state = parse(&std::fs::read_to_string(&path).ok()?)?;
            Some(Preset { name, state })
        })
        .collect();
    presets.sort_by_key(|preset| preset.name.to_lowercase());
    presets
}

/// A preset name that is safe as a file name on every system, or `None` if nothing is left.
fn clean_name(name: &str) -> Option<String> {
    let allowed =
        |character: &char| character.is_alphanumeric() || " -_()'&+,".contains(*character);
    let cleaned: String = name.chars().filter(allowed).take(64).collect();
    let cleaned = cleaned.trim();
    (!cleaned.is_empty()).then(|| cleaned.to_owned())
}

/// The folder for the user presets of a plugin, following each system's convention.
fn user_folder(vendor: &str, plugin: &str) -> Option<PathBuf> {
    let variable =
        |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let data = if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library").join("Application Support")
    } else if cfg!(target_os = "windows") {
        variable("APPDATA")?
    } else {
        variable("XDG_DATA_HOME")
            .or_else(|| Some(variable("HOME")?.join(".local").join("share")))?
    };
    Some(data.join(clean_name(vendor)?).join(clean_name(plugin)?).join("Presets"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRIGHT: &str =
        r#"{ "version": "0.1.0", "params": { "cutoff": { "f32": 9.0 } }, "fields": {} }"#;
    const DARK: &str =
        r#"{ "params": { "cutoff": { "f32": 2.0 }, "wave": { "string": "saw" } }, "fields": {} }"#;

    /// An empty folder that is removed again at the end of the test.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir()
                .join(format!("plugin-kit-presets-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Self(folder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn factory_presets_are_listed_and_broken_ones_left_out() {
        let presets = Presets::in_folder(None).with_factory(&[
            ("Bright", BRIGHT),
            ("Broken", "{ not json"),
            ("Dark", DARK),
        ]);
        assert_eq!(presets.names().collect::<Vec<_>>(), ["Bright", "Dark"]);
        assert_eq!(presets.current(), None);
    }

    #[test]
    fn a_saved_preset_is_found_again_after_the_factory_ones() -> Result<(), String> {
        let scratch = Scratch::new("save");
        let state = parse(DARK).ok_or("the test preset is broken")?;

        let mut presets =
            Presets::in_folder(Some(scratch.0.clone())).with_factory(&[("Bright", BRIGHT)]);
        presets.save("  My: bass/1  ", &state)?;
        presets.save("another", &state)?;
        assert_eq!(presets.current(), Some("another"));
        assert!(scratch.0.join("My bass1.json").is_file(), "the name is made safe for a file");

        // A fresh look at the folder, as when the window opens the next time.
        let presets =
            Presets::in_folder(Some(scratch.0.clone())).with_factory(&[("Bright", BRIGHT)]);
        assert_eq!(presets.names().collect::<Vec<_>>(), ["Bright", "another", "My bass1"]);
        let saved = presets.user.iter().find(|preset| preset.name == "My bass1");
        assert_eq!(saved.map(|preset| preset.state.params.len()), Some(2));
        Ok(())
    }

    #[test]
    fn saving_needs_a_name_and_a_folder() -> Result<(), String> {
        let state = parse(BRIGHT).ok_or("the test preset is broken")?;
        let scratch = Scratch::new("name");
        assert!(Presets::in_folder(None).save("Name", &state).is_err());
        assert!(Presets::in_folder(Some(scratch.0.clone())).save(" /?* ", &state).is_err());
        Ok(())
    }

    #[test]
    fn previous_and_next_walk_the_list_and_wrap_around() {
        let mut presets =
            Presets::in_folder(None).with_factory(&[("A", BRIGHT), ("B", DARK), ("C", DARK)]);
        assert_eq!(presets.neighbour(1), Some(0), "nothing chosen: next is the first");
        assert_eq!(presets.neighbour(-1), Some(2), "and previous is the last");
        presets.current = Some("C".to_owned());
        assert_eq!(presets.neighbour(1), Some(0));
        assert_eq!(presets.neighbour(-1), Some(1));
        assert_eq!(Presets::in_folder(None).neighbour(1), None);
    }

    #[test]
    fn a_preset_tells_which_parameters_it_sets() {
        assert_eq!(param_ids(DARK), Some(vec!["cutoff".to_owned(), "wave".to_owned()]));
        assert_eq!(param_ids("[]"), None);
    }

    #[test]
    fn the_user_folder_is_named_after_vendor_and_plugin() {
        if let Some(folder) = user_folder("Some Vendor", "Starter Synth") {
            assert!(folder.ends_with("Some Vendor/Starter Synth/Presets"), "{}", folder.display());
        }
        assert_eq!(clean_name("  a/b:c  "), Some("abc".to_owned()));
        assert_eq!(clean_name("///"), None);
    }

    #[test]
    fn the_bar_draws_and_starts_naming_without_a_host() {
        let mut presets = Presets::in_folder(None).with_factory(&[("Bright", BRIGHT)]);
        egui::__run_test_ui(|ui| presets.show(ui));
        presets.naming = Some("New".to_owned());
        egui::__run_test_ui(|ui| presets.show(ui));
        assert!(presets.problem.is_none());
    }
}
