# Your first plugin: a tremolo

A tremolo turns the volume up and down, a few times per second. It is a good first plugin:
small, and it has everything a plugin has. You will touch four files, in the order in which
you will always touch them:

1. `dsp.rs`: the sound
2. `tests/dsp.rs`: the proof that it works
3. `params.rs`: what the user can change
4. `editor.rs`: the window

The finished, more complete version is `examples/tremolo`.

## Start

```sh
cargo xtask new my-tremolo
cargo xtask dev my-tremolo
```

Leave the second command running. It shows the plugin as an app, plays a drum loop through
it, and restarts whenever you save a file.

## 1. The sound

Open `plugins/my-tremolo/src/dsp.rs`. It holds a small effect that changes the level.
Replace everything below the comment at the top with this:

```rust
use dsp_kit::{Lfo, ProcessContext, ProcessSpec, Processor, Smoother, num_frames};

/// The parameter values for one block of audio, in the units the DSP works with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// How many times per second the volume goes down and up again.
    pub rate_hz: f32,
    /// How far the volume dips: 0.0 not at all, 1.0 down to silence.
    pub depth: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { rate_hz: 4.0, depth: 0.5 }
    }
}

#[derive(Debug)]
pub struct MyTremolo {
    /// A slow wave between -1 and 1.
    lfo: Lfo,
    /// Glides to a new depth instead of jumping there.
    depth: Smoother,
}

impl Default for MyTremolo {
    fn default() -> Self {
        Self { lfo: Lfo::new(), depth: Smoother::linear(20.0) }
    }
}

/// The volume for one sample: full when the wave is at its top (1.0), dipping by `depth`
/// when it is at its bottom (-1.0).
pub fn gain_at(wave: f32, depth: f32) -> f32 {
    1.0 - depth * (0.5 - 0.5 * wave)
}

impl Processor for MyTremolo {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.lfo.prepare(spec.sample_rate);
        self.depth.prepare(spec.sample_rate);
        self.reset();
    }

    fn reset(&mut self) {
        self.lfo.reset();
        self.depth.reset();
    }

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        _ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        self.lfo.set_rate_hz(settings.rate_hz);
        self.depth.set_target(settings.depth);

        for frame in 0..num_frames(audio) {
            let gain = gain_at(self.lfo.next(), self.depth.next());
            for channel in audio.iter_mut() {
                channel[frame] *= gain;
            }
        }
    }
}
```

What is going on:

- **`Settings`** is everything the DSP needs to know for one block of audio, as plain
  numbers. No plugin types, no knobs. What a block is:
  [How a plugin gets its audio](basics.md#blocks).
- **The struct** holds what must be remembered from one block to the next: where the
  LFO is, and where the depth is on its way to.
- **The `Smoother`** is there because a volume that jumps makes a click. When the user
  turns the depth knob, the smoother glides to the new value in 20 ms.
- **`prepare`** runs before audio starts, when the sample rate is known. **`reset`** runs
  when playback starts over. **`process`** runs for every block of audio: `audio` is one
  slice of samples per channel, and you change them in place.
- **`audio[channel][frame]`**: a *frame* is one moment in time, with one sample for every
  channel. The loop computes one gain per frame and uses it for all channels, so left and
  right stay together.

The app does not build yet: the other files still talk about a `gain` setting.

## 2. The proof

Open `plugins/my-tremolo/tests/dsp.rs` and replace the two tests:

```rust
#[test]
fn conformance() {
    Conformance::effect(MyTremolo::default)
        .with_settings("default", Settings::default())
        .with_settings("fast and deep", Settings { rate_hz: 20.0, depth: 1.0 })
        .with_settings("off", Settings { rate_hz: 0.1, depth: 0.0 })
        .run();
}

#[test]
fn the_volume_dips_as_far_as_the_depth_says() {
    // A constant signal makes the volume directly visible in the output.
    let input = on_all_channels(&signals::constant(1.0, 48_000), 2);
    let settings = Settings { rate_hz: 4.0, depth: 0.5 };
    let host = TestHost::new(SAMPLE_RATE, 256);
    let output = host.render(&mut MyTremolo::default(), &settings, &input);

    let lowest = output.audio[0].iter().copied().fold(f32::MAX, f32::min);
    let highest = output.audio[0].iter().copied().fold(f32::MIN, f32::max);
    assert!((lowest - 0.5).abs() < 0.01, "lowest volume: {lowest}");
    assert!((highest - 1.0).abs() < 0.01, "highest volume: {highest}");
}
```

In the `use` lines at the top of the file, remove `measure` (the new test does not use
it).

`conformance` is the important one. It runs your DSP through the checks every plugin must
pass: the same output whatever block size the host uses, no memory allocation while
processing, no NaNs, and more. You get it for free; you only name the settings to try.

## 3. The parameters

Open `plugins/my-tremolo/src/params.rs`. Replace the `gain` parameter by two of your own:

```rust
use crate::dsp::Settings;
use nice_plug::prelude::*;
use plugin_kit::params::{bypass_param, freq_param, percent_param};

#[derive(Params)]
pub struct MyTremoloParams {
    #[id = "rate"]
    pub rate: FloatParam,

    #[id = "depth"]
    pub depth: FloatParam,

    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for MyTremoloParams {
    fn default() -> Self {
        Self {
            //                name    default  range in Hz
            rate: freq_param("Rate", 4.0, 0.1..=20.0),
            //                    name     default as a fraction: 50 %
            depth: percent_param("Depth", 0.5),
            bypass: bypass_param(),
        }
    }
}

impl MyTremoloParams {
    pub fn settings(&self) -> Settings {
        Settings { rate_hz: self.rate.value(), depth: self.depth.value() }
    }
}
```

Keep the test at the bottom of the file: it checks that the defaults here and in `dsp.rs`
agree.

The `#[id = "rate"]` is how the host remembers the parameter in saved projects. Choose it
once and never change it.

## 4. The window

Open `plugins/my-tremolo/src/editor.rs` and replace the `draw` function and the imports
above it:

```rust
use crate::dsp::gain_at;
use crate::params::MyTremoloParams;
use dsp_kit::lfo::Shape;
use egui::Ui;
use plugin_kit::OutputLevel;
use plugin_kit::widgets::{knob, output_meter, toggle};
use ui_kit::{ShapeView, Theme, header, row};

/// The size of the window in points: width, height.
pub const SIZE: (u32, u32) = (400, 330);

pub fn draw(ui: &mut Ui, params: &MyTremoloParams, output: &OutputLevel) {
    let theme = Theme::of(ui.ctx());

    header(ui, "My Tremolo", concat!("v", env!("CARGO_PKG_VERSION")));

    // The volume over one round of the LFO, drawn with the function the DSP uses.
    let depth = params.depth.value();
    ShapeView::new(|phase| gain_at(Shape::Sine.value_at(phase), depth))
        .unipolar()
        .height(92.0)
        .show(ui);

    row(ui, |ui| {
        knob(&params.rate).large().accent(theme.motion).show(ui);
        knob(&params.depth).large().accent(theme.level).show(ui);
        toggle(&params.bypass).show(ui);
        output_meter(output).show(ui);
    });
}
```

Save. The app restarts, and you hear and see a tremolo. Drag a knob up and down;
double-click it to go back to the default; hold Shift for fine steps.

The display draws the same `gain_at` function that the DSP uses, so what you see is what
you hear. That is why it is a function of its own.

## 5. Check and install

```sh
cargo test -p my-tremolo
cargo xtask install my-tremolo
```

Rescan plugins in your DAW: "My Tremolo" is there.

## What you did not have to do

You did not touch `lib.rs`. It presents the other three files to the host, and it rarely
needs changes. You also did not write code for saving projects, automation, bypass, the
level meter or resizing: those come with the template.

## Where to go from here

- Compare with `examples/tremolo`: it adds tempo sync, a choice of wave shapes, and rounds
  off the corners of the square wave so it does not click.
- Exercise: add a "Shape" parameter. `choice_param` in `plugin_kit::params` and the
  `Shape` enum in `examples/tremolo/src/params.rs` show how.
- Read [Architecture](concepts/architecture.md) to see why the files are split the way
  they are.
