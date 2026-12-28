# The window

The window is drawn with [egui](https://docs.rs/egui), an *immediate mode* GUI: there are
no widget objects to create and keep in sync. `editor.rs` has one function that draws the
whole window, and it is called again for every frame, about 60 times per second. It reads
the parameters and draws what they are *now*.

```rust
pub const SIZE: (u32, u32) = (264, 212);

pub fn draw(ui: &mut Ui, params: &GainParams, output: &OutputLevel) {
    let theme = Theme::of(ui.ctx());

    header(ui, "Starter Gain", concat!("v", env!("CARGO_PKG_VERSION")));
    row(ui, |ui| {
        knob(&params.gain).large().bipolar().accent(theme.level).show(ui);
        toggle(&params.bypass).show(ui);
        output_meter(output).show(ui);
    });
}
```

Everything `ui_kit` has, in its two themes:

<img src="../images/widgets-graphite.png" alt="All widgets of ui-kit, dark theme" width="800">

<img src="../images/widgets-aluminium.png" alt="All widgets of ui-kit, light theme" width="800">

## Controls for parameters

<img src="../images/knobs.png" alt="Knobs: plain, with a default mark, modulated, bipolar, stepped" width="560">

`plugin_kit::widgets` connects a widget to a parameter: name, value text, default and
range come from the parameter, and changes go to the host.

| Function | Gives |
|---|---|
| `knob(&param)` | A rotary knob. `.large()`, `.small()`, `.bipolar()`, `.accent(color)` |
| `slider(&param)` | A fader, horizontal or vertical |
| `toggle(&param)` | An on/off switch |
| `selector(&param)` | A row of buttons for a few choices |
| `dropdown(&param)` | A list for many choices |
| `xy_pad(&x, &y)` | Two parameters on one surface |
| `output_meter(&level)` | The level meter of the plugin's output |
| `controls(ui, &[..])` | A fitting control for each parameter in a list, for a quick start |

All continuous controls behave the same:

- drag up or down to change, hold **Shift** for fine steps;
- **double-click** (or Ctrl/Cmd-click) to go back to the default;
- mouse wheel and arrow keys work too.

Knobs can show more than their value: `.modulation(amount, color)` draws a second arc for
how far something moves the parameter, `.modulated_value(..)` a marker for where it is
right now.

## Layout

| Function | Does |
|---|---|
| `header(ui, title, version)` | The title line at the top |
| `row(ui, \|ui\| ..)` | Things side by side |
| `column(ui, \|ui\| ..)` | Things below each other |
| `section(ui, "Name", \|ui\| ..)` | A named group |

The window has a fixed size, the `SIZE` constant. When you add controls, make it larger
until everything fits.

## Colour

Take colours from the `Theme`, and your window stays consistent, in the light theme and in
the dark one. Controls are colour-coded by what they do, like the knob caps on a mixing
desk:

| | For |
|---|---|
| `theme.level` | Loudness: gain, volume, threshold, mix |
| `theme.time` | Time: delay, attack, release |
| `theme.tone` | Timbre: frequency, resonance, drive |
| `theme.motion` | Movement: LFO rate and depth |

Two themes come with the template, `Theme::aluminium()` (light) and `Theme::graphite()`
(dark). To choose in `lib.rs`: `EditorWindow::new(width, height).with_theme(Theme::graphite())`.
A theme is a plain struct of colours: make your own by changing fields.

## Displays

Anything that shows a signal or a curve sits in a dark *screen*. Ready-made:

| Widget | Shows | Used in |
|---|---|---|
| `ShapeView` | One round of a wave: LFO shapes, waveshapers | `tremolo`, `saturator`, `synth` |
| `EnvelopeView` | An ADSR envelope, with handles to drag | `synth` |
| `WaveformView` | A recording, with a playhead | `sampler` |
| `SpectrumView` | A spectrum | `analyzer`, `eq` |
| `LevelMeter` | A level, or gain reduction | `compressor` |
| `Keyboard` | Piano keys to click on, lit while sounding | `synth`, `arp`, `sampler` |

### Your own display

`Screen` is the base all of those are built on. You say what the axes mean, and then draw
in your own units (seconds, Hz, dB) instead of pixels:

```rust
Screen::new()
    .x_range(0.0, 1.0)          // or .x_log(20.0, 20_000.0) for frequencies
    .y_range(-1.0, 1.0)
    .height(120.0)
    .show(ui, |canvas| {
        canvas.grid_y(&[0.0]);
        canvas.plot(|x| (x * std::f32::consts::TAU).sin(), Pen::trace());
        canvas.dot(0.25, 1.0, Pen::trace());
    });
```

The canvas draws lines, function plots, bars, filled areas, grids, labels, waveforms and
spectra, and has handles the user can drag (`canvas.handle(..)`). `Pen::trace()` is the
glowing line, `Pen::ghost()` a faint one for references. Call `canvas.animate()` when the
picture changes without the mouse moving, so it is redrawn continuously.

Look at `crates/ui-kit/src/displays.rs`: each ready-made display is a few dozen lines on
top of `Screen`, and a good starting point for yours.

### Your own control

`ui_kit::control` is the other base: the *behaviour* of a control (dragging, fine
adjustment, reset, wheel, keys), without the looks. `Knob`, `Slider` and `Toggle` are built
on it. A new kind of fader is that behaviour plus a dozen lines of drawing.

## Windows with a memory

A window that has to remember something between frames (the preset list, a text field) is
a struct with a `draw` method instead of a function. `lib.rs` creates it when the window
opens. See the `View` in `examples/synth/src/editor.rs`.

## Draw what the DSP does

To show a curve that matches the sound, put the formula in a small function in `dsp.rs`
and call it from both: the tremolo draws `gain_at`, the saturator its shaping function,
the EQ the response of its filters. The picture can then never disagree with the sound.

## Rules

- **The window reads; it does not compute sound.** It gets the parameters, and handles
  for what the DSP wants to show.
- **Never block.** No file dialogs or loading in `draw`: start a background task
  (`examples/sampler`).
- **The window may not exist.** The plugin runs with the window closed, and several
  windows of several instances may be open. Nothing in the DSP may depend on it.
