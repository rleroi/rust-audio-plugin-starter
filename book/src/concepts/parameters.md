# Parameters

A parameter is a value that the user and the host can change: the host shows it in its
automation lanes, saves it with the project, and sends changes while the plugin runs.

## Declaring them

```rust
#[derive(Params)]
pub struct DelayParams {
    #[id = "time"]
    pub time: FloatParam,

    #[id = "feedback"]
    pub feedback: FloatParam,
}

impl Default for DelayParams {
    fn default() -> Self {
        Self {
            time: time_param("Time", 250.0, 1.0..=2_000.0),
            feedback: percent_param("Feedback", 0.4),
        }
    }
}
```

## The builders

`plugin_kit::params` has a builder for each usual kind. They set the range, the curve of
the knob, the unit and how the value is shown and typed in.

| Builder | For | Shows as |
|---|---|---|
| `db_param(name, default_db, range_db)` | Levels | `-6.0 dB` |
| `freq_param(name, default_hz, range_hz)` | Frequencies | `440 Hz`, `2.50 kHz` |
| `time_param(name, default_ms, range_ms)` | Times | `250 ms`, `1.50 s` |
| `percent_param(name, default)` | Amounts, 0 to 1 | `40 %` |
| `percent_param_in(..)` | Amounts in another range | `150 %` |
| `bipolar_param(name, default)` | -1 to 1, zero in the middle | `-25 %` |
| `pan_param(name)` | Left to right | `30L`, `C` |
| `factor_param(name, default, range)` | Ratios | `4.0` |
| `int_param(name, default, range)` | Whole numbers | `3` |
| `choice_param(name, default)` | One of a list (an `enum`) | the name of the choice |
| `note_length_param(name, default)` | Note lengths, for tempo sync | `1/8`, `1/4 dotted` |
| `bypass_param()` | The bypass switch the host knows about | |

Frequencies and times get a logarithmic knob (as much travel from 100 to 200 Hz as from
1 to 2 kHz), levels are linear in dB. That is what people expect.

## IDs are forever

`#[id = "time"]` is the name under which the host stores the parameter in projects and
automation. Rules:

- Never change an ID after you have released the plugin.
- Never reuse the ID of a removed parameter for something else.
- The field name and the display name are free to change.

The same goes for the choices of an enum parameter: give each an `#[id = "..."]` and you
can rename and reorder them later (see `examples/tremolo/src/params.rs`).

## From parameters to the DSP

The DSP does not see parameters. It sees `Settings`, built before every block:

```rust
impl DelayParams {
    pub fn settings(&self) -> Settings {
        Settings {
            time_ms: self.time.value(),
            feedback: self.feedback.value(),
        }
    }
}
```

This is where units are converted: a knob in dB becomes a gain factor
(`dsp_kit::math::db_to_gain`), an enum parameter becomes the DSP's own enum.

Every plugin has a small test that the defaults of the parameters and of `Settings` agree.

## Smoothing

A knob that is turned sends new values block by block. Used directly, each step is a small
click. The DSP therefore glides to new values:

```rust
self.gain.set_target(settings.gain);     // once per block
let gain = self.gain.next();             // once per sample
```

`Smoother::linear(20.0)` reaches the target in 20 ms. Smooth what is multiplied with the
signal or changes a delay time; a choice between modes needs something else (a short
crossfade), and many settings need nothing.

## Automation

Works without doing anything. When the user moves a control in the window, the widgets in
`plugin_kit::widgets` tell the host "started, changed, finished", which is what the host
needs to record automation and to offer undo.

## Parameters per note

CLAP hosts can modulate a parameter for a single voice of a synthesizer ("polyphonic
modulation"). `examples/synth` shows it for the filter cutoff.

## Removing or changing parameters later

A project saved with an old version must still load. Adding a parameter is always safe
(old projects get its default). Changing the *meaning* of a value is not: see
[State and presets](state.md).
