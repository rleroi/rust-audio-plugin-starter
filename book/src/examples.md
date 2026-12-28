# The example plugins

Eleven plugins that build on each other. Each shows a few new ideas and is small enough to
read in one sitting. In the DAW they are called "Starter Gain", "Starter Tremolo" and so
on, so they cannot be confused with real products.

Try any of them:

```sh
cargo xtask dev delay            # as an app
cargo xtask install delay        # in your DAW
cargo xtask install --all        # all of them
```

When you no longer need them, delete the `examples` folder and their entries in
`bundler.toml`. Nothing else depends on them.

## 1. gain

<img src="images/gain.png" alt="The window of Starter Gain" width="264">

*One knob.* The anatomy of a plugin: the four files, a smoothed parameter, bypass, a level
meter, tests, a benchmark.

Exercise: add a "Pan" knob (`pan_param`, `dsp_kit::math::equal_power_mix`).

## 2. tremolo

<img src="images/tremolo.png" alt="The window of Starter Tremolo" width="504">

*An LFO moves the volume.* Choice parameters, tempo sync that follows the song position, a
display that draws what the DSP does, a value passed from the DSP to the window.

This is the plugin the [tutorial](tutorial.md) builds.

Exercise: make it an auto-pan. The left channel gets the wave, the right its opposite.

## 3. delay

<img src="images/delay.png" alt="The window of Starter Delay" width="590">

*Echoes.* DSP with a memory: delay lines allocated in `prepare`, feedback that cannot run
away, changing the delay time without clicks, ping-pong, echoes that get darker, a tail that is reported to the
host, dry/wet.

Exercise: add a "Freeze" switch: while it is on, the feedback is 100 % and nothing new
goes into the delay line, so what is in there repeats forever. What must `tail` say
then?

## 4. saturator

<img src="images/saturator.png" alt="The window of Starter Saturator" width="652">

*Distortion.* A nonlinear shaper with oversampling against aliasing, latency that is
reported and stays constant, a dry signal that is delayed to match, a display of the
shaping curve.

Exercise: add a shape of your own to `dsp_kit::shapers` and the selector.

## 5. eq

<img src="images/eq.png" alt="The window of Starter EQ" width="620">

*Four bands.* Biquad filters, a response curve computed from the same coefficients the
DSP uses, bands that are dragged on the display, a spectrum behind the curve.

Exercise: add a fifth band.

## 6. linear-eq

<img src="images/linear-eq.png" alt="The window of Starter Linear EQ" width="620">

*The same equalizer, with linear phase.* The curve of the four bands is handed to one
long filter that works with FFTs. It shifts no frequency against another, and is late as
a whole instead: latency that is reported to the host and stays the same whatever the
settings, a bypass that is late by the same amount.

Put it next to `eq` on a drum loop, with a narrow, high boost: this one swells faintly
*before* each hit. [Filters: IIR, FIR and FFT](concepts/filters.md) explains why.

Exercise: add a "Mix" knob. The dry signal has to be delayed by the latency
(`dsp_kit::mix::DryWet` does that).

## 7. compressor

<img src="images/compressor.png" alt="The window of Starter Compressor" width="784">

*Dynamics.* A sidechain input, an envelope follower, a gain computer with a soft knee,
lookahead, a gain-reduction meter.

Exercise: turn it into a gate. Below the threshold the signal is turned down instead of
above it.

## 8. analyzer

<img src="images/analyzer.png" alt="The window of Starter Analyzer" width="640">

*A spectrum display.* Audio is passed to the window without locks; the FFT runs in the
window, not on the audio thread; nothing is computed while the window is closed.

Exercise: add a "freeze" switch.

## 9. synth

<img src="images/synth.png" alt="The window of Starter Synth" width="960">

*A polyphonic synthesizer.* Notes, 16 voices with voice stealing, oscillator, filter and
envelope per voice, pitch bend, MPE and per-note expression, polyphonic modulation in CLAP
hosts, presets, an on-screen keyboard.

Exercise: add a second oscillator, an octave below, with its own level knob.

## 10. arp

<img src="images/arp.png" alt="The window of Starter Arp" width="600">

*An arpeggiator.* Notes in, notes out; in time with the song, to the sample; every note it
starts is ended.

Where to put a MIDI effect differs per host: see
[DAWs and troubleshooting](daws.md#midi-effects).

Exercise: add a "Chord" pattern that plays all held notes at once on every step.

## 11. sampler

<img src="images/sampler.png" alt="The window of Starter Sampler" width="640">

*Plays a recording.* A file dialog, decoding on a background thread (WAV, AIFF, FLAC, MP3,
Ogg Vorbis), handing the result to the audio thread without locks, remembering the file in
the project.

Exercise: add a "Reverse" switch.

## How they are laid out

All of them have the same files:

```text
examples/delay/
  Cargo.toml
  src/lib.rs        the shell
  src/params.rs     the parameters
  src/dsp.rs        the sound
  src/editor.rs     the window
  src/main.rs       the standalone app (three lines)
  tests/dsp.rs      tests of the sound
  tests/golden/     accepted recordings, for the snapshot test
  benches/process.rs
```
