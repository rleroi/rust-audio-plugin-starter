# Glossary

**ADSR.** Attack, decay, sustain, release: the four stages of the usual envelope.

**Aliasing.** Frequencies above half the sample rate cannot be stored and come back as
wrong, lower ones. Distortion and naive oscillators cause it.

**Audio thread.** The thread on which the host calls `process`. It must never wait.

**Automation.** The host changing a parameter over time, as drawn in a lane by the user.

**Block (buffer).** The chunk of audio the host hands to the plugin at once, typically 32
to 2048 frames. `process` is called once per block. See [How a plugin gets its audio](basics.md#blocks).

**Bundle.** A plugin as it is installed: a folder (macOS, VST3) or file ending in `.vst3`
or `.clap`.

**Bus.** A group of channels that belong together: the main input, the sidechain, the
output.

**Bypass.** Passing the signal through unchanged.

**CLAP.** An open plugin format, MIT-licensed.

**DAW.** Digital audio workstation: Ableton Live, FL Studio, Reaper and the like. See
*host*.

**dB (decibel).** A logarithmic measure of level. 0 dB is unchanged, -∞ dB is silence.
+6 dB is twice the amplitude (the sample values, which is what a plugin multiplies:
`db_to_gain` is `10^(dB/20)`). Power goes with the square of the amplitude, so +3 dB is
twice the power, and +6 dB four times. Neither is "twice as loud" to the ear: that takes
about +10 dB.

**Denormal.** A number so close to zero that processors compute with it very slowly.

**DSP.** Digital signal processing: the code that computes the sound.

**Dry / wet.** The unprocessed and the processed signal.

**Envelope.** A value that changes over the course of a note or follows the loudness of
a signal.

**FFT.** Fast Fourier transform: turns a block of samples into its spectrum and back.

**FIR.** A filter whose output is a weighted sum of recent input samples only. Can have
linear phase. See [Filters](concepts/filters.md).

**Frame.** One moment in time: one sample for each channel.

**Host.** The program that loads the plugin.

**IIR.** A filter that also uses its own recent output. Cheap, without latency, shifts
phase. See [Filters](concepts/filters.md).

**Latency.** The delay a plugin adds, which it reports so the host can compensate.

**LFO.** Low frequency oscillator: a slow wave used to move a parameter.

**Linear phase.** All frequencies are delayed by the same time, so none shifts against
another.

**MIDI.** The standard for notes and controller movements.

**MPE.** MIDI Polyphonic Expression: each note gets its own channel, so each can bend and
swell on its own.

**Normalized value.** A parameter's value mapped to 0…1, the form hosts work with.

**Oversampling.** Running part of the DSP at a multiple of the sample rate, to push
aliasing out of hearing range.

**Parameter.** A value of the plugin that the host knows about: it can be automated and
is saved with the project.

**Polyphony.** How many notes can sound at once.

**Preset.** A stored set of parameter values.

**Real-time safe.** Code that always finishes in a short, known time: no allocation, no
locks, no waiting.

**Sample.** One number of an audio signal. Also: a recording that an instrument plays.

**Sample rate.** Samples per second, usually 44 100 or 48 000.

**Sidechain.** A second input a plugin listens to without passing it on.

**Smoothing.** Letting a value glide to its target instead of jumping.

**Standalone.** The plugin as a program of its own, without a host.

**State.** Everything a plugin saves in the host's project.

**Tail.** The sound a plugin still makes after its input has stopped.

**Transport.** The host's play state, tempo and song position.

**Voice.** One of the sound generators of a polyphonic instrument: one per sounding note.

**VST3.** Steinberg's plugin format, the most widely supported one.
