# The `cargo xtask` commands

`cargo xtask` is this project's own command line tool. It is a Rust program in the `xtask`
folder, built on first use. `cargo xtask --help` lists the commands, and
`cargo xtask <command> --help` explains each.

Where a command takes plugins: name one or more, or `--all` for every plugin in `plugins/`
and `examples/`. Without either, most commands mean "the plugins in `plugins/`".

## Every day

| Command | Does |
|---|---|
| `cargo xtask new <name>` | Start a plugin in `plugins/`. `--kind effect` (the default), `instrument` or `midi-effect`. `--title "My Name"` sets what the DAW shows. |
| `cargo xtask dev <plugin>` | Run the plugin as an app and restart it whenever you save a file. Effects get a drum loop to work on (`--no-signal` turns it off). Arguments after `--` go to the app, for example `-- --help`. |
| `cargo xtask install <plugins>` | Build and copy to your personal plugin folders. `--system` installs for all users (needs administrator rights). |
| `cargo xtask uninstall <plugins>` | Remove them again. |
| `cargo xtask list` | Which plugins are in this workspace? |

## Checking

| Command | Does |
|---|---|
| `cargo xtask test [plugins]` | Run the tests. |
| `cargo xtask validate <plugins>` | Check the built plugins with pluginval and clap-validator. `--strictness 1..10`. |
| `cargo xtask golden [plugins]` | Compare the sound with the accepted recordings. `--update` accepts the current sound. |
| `cargo xtask bench [plugins]` | Measure the CPU use of the DSP. |
| `cargo xtask lint-arch` | Check that DSP code is free of framework and GUI code. |
| `cargo xtask ci` | All checks the CI server runs. |

## Building and shipping

| Command | Does |
|---|---|
| `cargo xtask bundle <plugins>` | Build `.vst3` and `.clap` bundles into `target/bundled`. `--standalone` adds the app, `--universal` builds for Apple silicon and Intel in one (macOS), `--debug` skips optimization. |
| `cargo xtask package <plugins>` | Build installers into `target/dist`. See [Shipping](shipping.md). |

## Setting up

| Command | Does |
|---|---|
| `cargo xtask doctor` | Is this computer ready? Says what is missing and how to get it. |
| `cargo xtask setup` | Download the validators and other tools into `target/tools`. Nothing is installed system-wide. |

## Where plugins are installed

| System | VST3 | CLAP |
|---|---|---|
| macOS | `~/Library/Audio/Plug-Ins/VST3` | `~/Library/Audio/Plug-Ins/CLAP` |
| Windows | `%LOCALAPPDATA%\Programs\Common\VST3` | `%LOCALAPPDATA%\Programs\Common\CLAP` |
| Linux | `~/.vst3` | `~/.clap` |

With `--system`: `/Library/Audio/Plug-Ins/..` on macOS and
`C:\Program Files\Common Files\..` on Windows.

## Files it reads

| File | What for |
|---|---|
| `vendor.toml` | Your name, URL and e-mail for the plugin info, and the prefix of the CLAP IDs of new plugins |
| `bundler.toml` | The name of each plugin as the DAW shows it |

## Changing the tool

It is ordinary Rust, in `xtask/src`: one file per command. Add what your project needs.
