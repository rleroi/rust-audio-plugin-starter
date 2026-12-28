# DSP cookbook

What is in `dsp-kit`, by what you want to do. Every item has documentation with an
example: `cargo doc -p dsp-kit --open`.

## Levels

| To | Use |
|---|---|
| Convert dB to a gain factor and back | `math::db_to_gain`, `math::gain_to_db` |
| Change a value without clicks | `Smoother` |
| Mix dry and wet | `mix::DryWet` (delays the dry signal to match latency) |
| Crossfade at constant loudness | `math::equal_power_mix` |
| Bypass without a click | `SoftBypass` (the engine already does this for you) |
| Measure a level for a meter | `Meter`, `meter::peak`, `meter::rms` |

## Filters

| To | Use |
|---|---|
| Gently remove highs or lows; smooth a control signal | `filters::OnePole` |
| Remove DC offset (after distortion) | `filters::DcBlocker` |
| EQ bands: peak, shelf, notch, high-pass, low-pass | `filters::Biquad` with `Coefficients` |
| A filter whose cutoff is modulated fast (synth filter) | `filters::Svf` |
| Draw the response of a filter | `Coefficients::gain_db_at` |
| A short lowpass or highpass that shifts no phase (crossovers) | `filters::Fir` |
| Any curve without phase shift (mastering EQ) | `filters::LinearPhaseFilter` (feature `fft`) |

A biquad is cheap and exact, but dislikes fast changes of its frequency. The SVF costs a
little more and stays stable when the cutoff is moved every sample. The last two have
latency. Which to take, and why: [Filters: IIR, FIR and FFT](concepts/filters.md).

## Time

| To | Use |
|---|---|
| Delay a signal | `DelayLine`: `write`, then `read`, `read_linear` or `read_cubic` |
| Convert milliseconds to samples | `math::ms_to_samples` |
| Convert a note length to time | `NoteValue` |

For delay times that move (chorus, flanger, tape wobble) read with interpolation:
`read_linear` is fine for slow movement, `read_cubic` keeps more of the highs.

## Movement

| To | Use |
|---|---|
| Move something slowly and periodically | `Lfo` (sine, triangle, square, ...; free or synced) |
| Follow the loudness of a signal | `envelope::EnvelopeFollower` |
| Shape a note over time | `adsr::Adsr` |
| Get random numbers without allocating | `Rng` |

## Dynamics

| To | Use |
|---|---|
| Decide how much to turn down at a given level | `dynamics::GainComputer` (threshold, ratio, knee) |
| React fast to peaks, slowly to their end | `EnvelopeFollower` with attack and release |

## Distortion

| To | Use |
|---|---|
| Shape a signal | `shapers` (soft clip, hard clip, fold, ...) |
| Avoid aliasing from distortion | `oversample::Oversampler` |

Distortion creates frequencies above what the sample rate can hold, and those fold back
as harsh, inharmonic tones. Oversampling runs the shaper at 2 or 4 times the sample rate
and filters before coming back down. It costs CPU and a few samples of latency.

## Sound sources

| To | Use |
|---|---|
| Make a tone | `osc::Oscillator` (sine, saw, square, triangle; band-limited) |
| Play a recording at any pitch | `sample::SampleBuffer` |
| Play several notes at once | `voice::Voices` |
| Convert a MIDI key to Hz | `math::midi_note_to_hz`, `Note::frequency_hz` |
| Change pitch by semitones | `math::semitones_to_ratio` |

## Showing things

| To | Use |
|---|---|
| Show a level | `Meter` |
| Show a position or state | `Readout` |
| Show a waveform or spectrum | `Scope`, `spectrum` (feature `fft`) |

## Test signals

`signals` has sine, sweep, noise, impulse, constant and silence, and the drum loop that
`cargo xtask dev` plays through effects.

## When `dsp-kit` does not have it

These crates work well in plugins. Check the licence before you add one:
`cargo xtask ci` refuses licences that would force your plugin to be open source
(`deny.toml` says which).

| Need | Crate |
|---|---|
| FFT | `realfft` (already used for spectrum displays) |
| Resampling of files | `rubato` |
| Reading audio files | `symphonia` (already used by the sampler) |
| Writing WAV files | `hound` (already used by the tests) |
| Lock-free queues | `rtrb` (already used by `handoff`) |
| SIMD | `wide` |

Add a dependency to `[workspace.dependencies]` in the root `Cargo.toml`, and then to your
plugin as `name.workspace = true`.

## Recipes

**A one-knob filter.** `OnePole::set_cutoff` in `process` (once per block is enough),
`lowpass` per sample, one `OnePole` per channel.

**A chorus.** A `DelayLine` per channel, read with `read_linear` at a delay of
`base + depth * lfo.next()`, mixed with the dry signal. Start from `examples/delay`.

**A gate.** `EnvelopeFollower` for the level; when it is under the threshold, glide the
gain to zero with a `Smoother`. Start from `examples/compressor`.

**Stereo width.** `mid = (l + r) / 2`, `side = (l - r) / 2`; scale `side`;
`l = mid + side`, `r = mid - side`. Remember that the input can be mono.

**A bit crusher.** Round each sample to steps: `(x * steps).round() / steps`. For the
sample-rate half, hold a sample for N frames.
