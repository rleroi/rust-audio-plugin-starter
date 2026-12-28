# Testing

Because the DSP is plain Rust, it can be tested like any Rust code: quickly, and without
a DAW.

```sh
cargo test -p my-plugin      # one plugin
cargo xtask test             # everything
```

The tests of a plugin are in `tests/dsp.rs`. There are four kinds.

## 1. Conformance: the checks every plugin must pass

```rust
#[test]
fn conformance() {
    Conformance::effect(Delay::default)
        .with_settings("default", Settings::default())
        .with_settings("longest, full feedback", Settings { time_ms: 2_000.0, feedback: 1.0, ..Settings::default() })
        .run();
}
```

One call, and your DSP is run through this, for each of the settings you name, at several
sample rates, in mono and stereo:

| Check | The mistake it finds |
|---|---|
| The same output for every block size | State that depends on how the host slices time |
| `reset` starts from scratch | Sound left over from before in delay lines, filters, phases |
| Only finite numbers | NaN or infinity from a division or a runaway feedback |
| No denormal numbers in the tail | A fade-out that makes the CPU crawl |
| No allocation in `process` | Clicks under load |
| Reported latency is the measured latency | Tracks that drift against each other |
| The tail ends when it says | Echoes cut off at the end of an export |
| It makes sound | Settings in the test that silence the plugin, so the other checks prove nothing |

When a check fails, the message says which one, with which settings, where in the output,
and why it matters.

Use `Conformance::instrument` and `Conformance::midi_effect` for the other kinds of
plugin: they play notes instead of sending audio, and also compare the outgoing events.

Give it the settings where things go wrong: the defaults, and the extremes of every
parameter.

## 2. Tests of your own

Feed the DSP a signal and state what must be true about the result.

```rust
#[test]
fn six_decibels_down_is_half_the_amplitude() {
    let input = on_all_channels(&signals::sine(440.0, 0.5, SAMPLE_RATE, 4800), 2);
    let settings = Settings { gain: db_to_gain(-6.0) };

    let output = TestHost::new(SAMPLE_RATE, 256).render(&mut Gain::default(), &settings, &input);

    let change_db = measure::peak_db(&output.audio[0]) - measure::peak_db(&input[0]);
    assert!((change_db + 6.0).abs() < 0.01);
}
```

The tools, all in `test-kit`:

| | |
|---|---|
| `TestHost::new(sample_rate, block_size)` | A stand-in for the DAW |
| `.with_transport(..)`, `.with_events(..)`, `.with_sidechain(..)` | Give it a tempo, notes, a sidechain signal |
| `.render(&mut dsp, &settings, &input)` | Run the DSP, get audio and events back |
| `.render_automated(&mut dsp, \|position\| settings, &input)` | The same with settings that change over time |
| `dsp_kit::signals` | Sine, sweep, noise, impulse, constant, silence |
| `measure::peak_db`, `rms_db`, `amplitude_at`, `gain_db_at`, `delay_between`, ... | What to look at in the result |

Good tests state a property of the sound, in words a musician would use: "an echo arrives
after the delay time", "a note ends after its release", "turning the knob does not click".

## 3. Golden files: did the sound change?

```rust
golden::assert_matches_golden("sweep-with-gain-change", &output.audio, SAMPLE_RATE);
```

The test compares the output with a recording in `tests/golden/` that you have accepted
as right. When you change the DSP and the sound changes without you meaning it to, this
test tells you. A new test has no recording yet: it fails and says how to make one.

```sh
cargo xtask golden               # compare
cargo xtask golden --update      # accept the current sound: for new tests, and for changes you meant
```

When the test fails it writes what it heard next to the accepted file
(`*.actual.wav`), so you can listen to both. Commit the golden files with your code.

## 4. Benchmarks: how much CPU?

```sh
cargo xtask bench my-plugin
```

Runs the DSP as fast as it can and reports how many times faster than real time it is.
"400 × real time" means one instance uses about 0.25 % of one core. The benchmark is in
`benches/process.rs`: give it the settings that cost the most.

## Checking the whole plugin

The tests above check the DSP. Two programs check the built plugin the way a host uses it:
[pluginval](https://github.com/Tracktion/pluginval) for VST3 and
[clap-validator](https://github.com/free-audio/clap-validator) for CLAP.

```sh
cargo xtask setup                            # once: downloads both
cargo xtask validate my-plugin
cargo xtask validate my-plugin --strictness 10
```

They open and close the window many times, automate all parameters at once, save and
restore state, use odd block sizes and sample rates, and more. Strictness 5 is what hosts
need; 10 is the hardest. All examples pass at 10.

## Everything at once

```sh
cargo xtask ci
```

Formatting, lints, all tests, documentation, the [architecture rule](concepts/architecture.md)
and the licences of the dependencies: what the CI server runs on every push. Run it
before you commit.

## What tests cannot tell you

Whether it sounds good. And whether it works in *your* host: load it, play, automate a
knob, save and reopen the project, before you call it done. [DAWs and
troubleshooting](daws.md) has a checklist.
