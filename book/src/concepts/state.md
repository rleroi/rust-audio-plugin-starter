# State and presets

## What the host saves

When the user saves a project, the host asks the plugin for its state and stores it. With
this template that is:

- **all parameters**, without doing anything;
- **every field marked `#[persist = "key"]`** in the parameters struct, for things that
  are not parameters.

The sampler remembers which file is loaded that way:

```rust
#[derive(Params)]
pub struct SamplerParams {
    #[id = "volume"]
    pub volume: FloatParam,

    /// Not a parameter: a host cannot automate a file name.
    #[persist = "sample-path"]
    pub sample_path: Mutex<String>,
}
```

When the project is opened again, the values are back before `activate` runs: the sampler
loads the file there.

Keep what you persist small and independent of the computer where possible. A path to a
file breaks when the project moves to another machine; say so in the window when the file
is missing (the sampler does).

## Old projects, new versions

Projects saved with version 1 of your plugin must load in version 2.

- **Adding a parameter**: safe. Old projects get the default.
- **Removing a parameter**: safe. The saved value is ignored. Do not reuse its ID.
- **Changing a range**: values outside the new range are clamped. Values inside keep
  their *meaning* only if the unit is the same.
- **Changing what a value means** (percent to dB): not safe. Add a new parameter with a
  new ID instead, or convert old state when it is loaded: the framework's
  `Plugin::filter_state` is called with the saved state and the version of the plugin
  that wrote it, before it is applied.

## Presets

`plugin_kit::Presets` adds a preset bar to a window: previous, next, a list, and "Save
as". `examples/synth` uses it:

```rust
const FACTORY_PRESETS: &[(&str, &str)] = &[
    ("Init", include_str!("../presets/init.json")),
    ("Soft pad", include_str!("../presets/soft-pad.json")),
];

// when the window is created:
let presets = Presets::new("Starter Synth").with_factory(FACTORY_PRESETS);

// in `draw`:
self.presets.show(ui);
```

- **Factory presets** are built into the plugin with `include_str!`, so there are no
  files to install.
- **User presets** are files in the user's data folder:

  | System | Folder |
  |---|---|
  | macOS | `~/Library/Application Support/<vendor>/<plugin>/Presets` |
  | Windows | `%APPDATA%\<vendor>\<plugin>\Presets` |
  | Linux | `~/.local/share/<vendor>/<plugin>/Presets` |

- A preset is the same state the host saves, as JSON:

  ```json
  {
    "version": "0.1.0",
    "params": {
      "cutoff": { "f32": 6.5 },
      "wave": { "i32": 1 }
    },
    "fields": {}
  }
  ```

To make a factory preset: set the plugin up the way you like, "Save as", and copy the file
from the folder above into the `presets/` folder of your plugin.

Give every factory preset a value for every parameter. Otherwise what the user hears
depends on what was set before. The synth has a test for it.

Loading a preset goes through the host, like loading a project. The host knows that the
values changed, and undo works where the host supports it.

This is the plugin's own preset system. Host preset formats (`.vstpreset`) are not
written; most hosts can save their own presets of any plugin anyway.
