# DAWs and troubleshooting

## Which host loads what

| Host | VST3 | CLAP | Notes |
|---|---|---|---|
| Ableton Live | yes | no | |
| FL Studio | yes | yes | |
| Bitwig Studio | yes | yes | |
| Reaper | yes | yes | |
| Cubase, Nuendo | yes | no | |
| Studio One | yes | yes | |
| Logic Pro, GarageBand | no | no | Audio Units only: [not in this version](framework.md#audio-units-later) |
| Pro Tools | no | no | AAX only |

Host support changes with versions: check the documentation of yours.

## What has been tested

Be honest with yourself about this table when you ship: it says what the *template* was
tested with, not what your plugin works in.

| | How |
|---|---|
| All examples and templates, macOS on Apple silicon | pluginval at strictness 10, clap-validator, the standalone app |
| Windows, Linux | Built and validated by the CI workflow, once you push to GitHub |
| Inside real hosts | By you: use the checklist below |

## A checklist for every host you care about

1. The plugin appears after a rescan.
2. The window opens, closes and opens again. Do it ten times.
3. Move a knob while recording automation; play it back.
4. Save the project, close the host, reopen: all settings are back.
5. Two instances in one project do not influence each other.
6. Set the audio buffer to 64 samples and to 2048: no dropouts, no change in sound.
7. Bypass, in the plugin and in the host: no click, no shift in timing.
8. Export the song: the result is what you heard, with the tails complete.
9. Instruments: play fast, play many notes, stop the song while keys are held.

## The plugin does not show up

- **Rescan.** Most hosts scan plugins only at startup or on request.
- **Is it where the host looks?** `cargo xtask install` prints where it copied to. Those
  are the standard folders ([list](xtask.md#where-plugins-are-installed)); a host that
  has been pointed elsewhere needs the folder added in its settings.
- **Ableton Live**: Settings → Plug-Ins: switch on "Use VST3 Plug-In System Folders",
  press "Rescan". On Windows, Live does not look in the per-user folder by default:
  switch on "Use VST3 Plug-In Custom Folder" and choose
  `%LOCALAPPDATA%\Programs\Common\VST3`, or install with `--system`.
- **FL Studio**: Options → Manage plugins → "Find installed plugins". New plugins appear
  under "Installed".
- **Did the host reject it?** Many hosts keep a list of plugins that failed to scan and
  never try them again: clear it in the plugin settings (Live: hold Alt/Option while
  pressing "Rescan").
- **Does it load at all?** `cargo xtask validate my-plugin` loads it the way a host does
  and says what is wrong.

## macOS: "cannot be opened" or "is damaged"

macOS marks everything that was downloaded, and refuses to load marked plugins that are
not signed and notarized. Plugins you build yourself are not marked, so you only meet
this with plugins that came from somewhere else, like your own release downloaded from
GitHub.

For your users: [sign and notarize](shipping.md#signing). For yourself, to remove the
mark:

```sh
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/"My Plugin.vst3"
```

## Windows

- The per-user plugin folders need no administrator rights, but not every host looks
  there. `cargo xtask install --system` (from a terminal run as administrator) uses the
  folders all hosts know.
- A plugin that is loaded in a running host cannot be overwritten: close the host before
  installing again.

## Linux

- Plugin windows use X11. On Wayland they run through XWayland, which every common
  desktop provides.
- Hosts: Bitwig Studio, Reaper and Ardour load VST3 and CLAP.
- `cargo xtask doctor` lists the libraries that are needed to build.

## The window

- **Blank or black window**: usually the graphics driver. Update it, and try the
  standalone app (`cargo xtask dev`) to see whether it is the host.
- **Wrong size on high-resolution screens**: the window follows the scale factor the
  host reports. Some hosts have a per-plugin switch for scaling (Live on Windows: "Auto-Scale
  Plug-In Window" in the plugin's context menu).
- **Keys go to the host instead of a text field**: some hosts keep the keyboard for
  their own shortcuts. Avoid relying on typing; every value can also be dragged.

## Sidechain

How to send a signal into a plugin's sidechain input:

- **Ableton Live**: open the plugin's device, unfold it with the triangle in its title
  bar, and choose the source under "Sidechain".
- **FL Studio**: route the source track to the plugin's track with "Sidechain to this
  track", then choose that input in the plugin wrapper's settings (the cogwheel,
  "Processing").
- **Bitwig Studio**: the sidechain source chooser in the plugin's device panel.
- **Reaper**: send from the source track to channels 3/4 of the plugin's track.

## MIDI effects

A plugin that sends notes (`arp`) needs a host that passes them on.

- **CLAP hosts (Bitwig)**: it is a note effect. Put it before an instrument.
- **Reaper**: put it before the instrument on the same track.
- **Ableton Live**: VST3 plugins cannot sit in front of an instrument as MIDI effects.
  Put the arp on a MIDI track of its own. On the instrument's track, set "MIDI From" to
  the arp's track and, below it, to the arp itself instead of "Pre FX". Set that track's
  monitor to "In".
- **FL Studio**: in the arp's wrapper settings (cogwheel), set a MIDI output port; set
  the same port as the input port of the instrument.

## Dropouts and clicks

- **Only in debug builds**: `cargo xtask install` builds optimized plugins; `--debug`
  does not. Debug builds also check for allocations, which costs time.
- **When a knob is turned**: a value jumps. [Smooth it](concepts/parameters.md#smoothing).
- **At small buffer sizes only**: something in `process` takes long now and then. Run
  the conformance test: it reports allocations.
- **After a while, with rising CPU use**: denormals. See
  [the rules](concepts/realtime.md#things-that-go-wrong-quietly).

## Seeing what the plugin says

The plugin logs to standard error. Start the host from a terminal to see it, or set the
environment variable `NICE_LOG` to a file path before starting the host. On macOS:

```sh
NICE_LOG=/tmp/plugin.log open -a "Ableton Live 11 Suite"
```

## Debugging

`cargo xtask dev my-plugin` runs the plugin as a normal program: a debugger, `dbg!` and
`println!` all work there. The `.vscode` folder has a launch configuration for it. To
debug inside a host, build with `cargo xtask install my-plugin --debug` and attach your
debugger to the host's process.
