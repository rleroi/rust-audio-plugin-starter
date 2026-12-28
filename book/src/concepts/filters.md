# Filters: IIR, FIR and FFT

This chapter is for when you need it: for a first plugin, the filters of `dsp-kit` can be
used without knowing how they work ([DSP cookbook](../cookbook.md)).

A filter makes some frequencies louder or quieter than others. There are three ways to
build one, and `dsp-kit` has all three. They differ in what they cost: CPU, delay, and
what they do to the *timing* of the sound.

| | IIR | FIR | FIR, computed with FFTs |
|---|---|---|---|
| In `dsp-kit` | `OnePole`, `Biquad`, `Svf` | `Fir` | `LinearPhaseFilter` |
| Work per sample | a handful of multiplications | one per tap: tens to hundreds | little, in bursts |
| Is the output late? | no | yes: 127 samples for a filter of 255 taps | yes: 3072 samples (64 ms) at 48 kHz |
| Are some frequencies later than others? | yes, those near the cutoff | no | no |
| Rings | after a sound | before and after | before and after |
| Good at | almost everything | short, steep filters | long filters with any curve |
| Example | `eq`, `synth` | | `linear-eq` |

Start with IIR. Reach for the others when you know why.

## Two kinds of "late"

The table has two rows about time, and they are easy to mix up.

**The whole output is late.** Everything comes out some samples after it went in, all
frequencies alike. This is *latency*. It does not change the sound: the host shifts the
other tracks by the same amount, and nobody hears it.

**Some frequencies are later than others.** A bass note and its overtones go in
together and come out slightly apart. This is *phase shift*. It is tiny and does change
the sound, mostly when the filtered signal is mixed with the unfiltered one: where the
two are shifted against each other, they partly cancel.

A filter that has none of the second kind is called **linear phase**. The name is
confusing: it does not mean "has phase", it means "delays every frequency by the same
time". The price is always the first kind: a linear-phase filter is late as a whole.

So the trade is: IIR is on time but shifts frequencies against each other. Linear phase
shifts nothing against anything but is late.

## IIR: filters that feed back

*Infinite impulse response.* The output is computed from the last few input samples
**and the last few output samples**:

```text
y[n] = b0·x[n] + b1·x[n-1] + b2·x[n-2] - a1·y[n-1] - a2·y[n-2]
```

That line is a biquad. Because the output feeds back into itself, a single click going
in rings on, in principle forever (hence "infinite"), like a struck bell. Five
multiplications give a steep, resonant filter. Analog filters work the same way, which
is why IIR filters sound familiar.

What you pay:

- **Phase shift.** Frequencies near the cutoff come out slightly later than others.
  Alone, you do not hear it. Mixed with the unfiltered signal, the shifted frequencies
  partly cancel.
- **Care with feedback.** Coefficients that are wrong, or changed too abruptly, make the
  filter blow up or click. `Svf` is the one built for cutoffs that move fast.

In `dsp-kit`: `OnePole` (gentle), `Biquad` (EQ shapes), `Svf` (synth filters).

## FIR: filters that only look back

*Finite impulse response.* The output is a weighted sum of the last N input samples,
and nothing else:

```text
y[n] = h0·x[n] + h1·x[n-1] + ... + h(N-1)·x[n-N+1]
```

The weights `h` are called *taps*. No feedback: a click going in is over after N
samples, and the filter can never blow up.

The length of an FIR filter is its number of taps: how many samples it looks back.

The special thing: when the taps are symmetric (the same read forwards and backwards),
every frequency is delayed by exactly the same time: half that number, in samples. A
filter of 255 taps delays everything by 127 samples, 2.6 ms at 48 kHz. Nothing shifts
against anything. That is **linear phase**.

What you pay:

- **Work.** N multiplications per sample. A steep filter in the bass needs thousands of
  taps.
- **Latency.** Half the number of taps, in samples, always. The longer (steeper, more
  exact in the bass) the filter, the later the output. It has to be [reported to the
  host](timing.md#latency).
- **Pre-ringing.** A filter rings; a symmetric one rings on *both* sides. Before a drum
  hit there is a faint swell that an IIR filter does not make. Narrow and steep settings
  make it audible.

In `dsp-kit`: `Fir`, with `Fir::lowpass` and `Fir::highpass` to make taps. Good for up
to a few hundred taps: crossovers, band-limiting.

## FFT: the same filter, computed in bulk

The FFT (*fast Fourier transform*) turns a stretch of samples into its **spectrum**: how
much of each frequency is in there, and back again. It cannot work on one sample at a
time: it needs a few hundred or thousand in a row. It is a tool rather than a filter,
and it shows up in two places:

**Looking at sound.** A spectrum display takes the latest samples, transforms them and
draws the result. That happens in the window, not on the audio thread: `analyzer` and
the curve displays of the EQs do it with `dsp_kit::spectrum::SpectrumAnalyzer`.

**Filtering with long FIR filters.** Summing 4000 products per sample is slow. But
filtering is the same as *multiplying spectra*: transform a stretch of audio, multiply
each frequency by what the filter does to it, transform back. For long filters that is
far cheaper. `LinearPhaseFilter` works this way: you give it a curve (a function from
frequency to gain), it makes the taps and filters one chunk of 1024 samples after
another.

That chunk is the filter's own business. It has nothing to do with the
[blocks](../basics.md#blocks) in which the host hands over audio: those can be 64 samples
or 2048, and the filter still works in chunks of 1024. Inside, it collects what comes in
until it has 1024 samples, runs its FFTs once, and hands out the result bit by bit.

It is still an FIR filter, with everything that goes with one. Only the arithmetic is
done differently.

What you pay on top: waiting for a chunk to fill up adds to the latency, and the work
comes in bursts instead of evenly. For `LinearPhaseFilter` at 48 kHz:

| | Samples |
|---|---|
| Half of its 4096 taps | 2048 |
| Waiting for a chunk of 1024 to fill | 1024 |
| Latency | 3072, or 64 ms |

The latency is the same whatever the buffer size of the host is.

## Which one?

- **A tone control, an EQ on a track, a synth filter, anything played live:** IIR. No
  latency, cheap, sounds right.
- **Splitting a signal into bands that are processed and summed again** (multiband
  compression, crossovers): linear phase keeps the sum intact. `Fir` if the split is
  not too low or steep, `LinearPhaseFilter` otherwise.
- **Parallel processing:** an EQ on a copy of a track, mixed with the original. With
  IIR the two partly cancel around each band; with linear phase they just add.
- **Mastering:** both are used. Linear phase for broad, gentle moves where the phase of
  an ordinary EQ would smear a mix; ordinary EQs where pre-ringing would soften
  transients.

Linear phase is not "better". It trades one artifact (phase shift) for two others
(latency and pre-ringing).

## Hearing the difference

Install `eq` and `linear-eq`. Both have the same four bands and draw the same curve.

1. On a drum loop, give each a narrow boost of 18 dB around 3 kHz. Listen to what
   happens just before each hit.
2. Put each on a duplicate of a track, with a bell on the slope of a prominent note,
   and mix the duplicate with the original. Switch between the two.

The tests of `linear-eq` state both effects in numbers:
`a_click_rings_equally_before_and_after` and `mixed_with_the_original_nothing_cancels`.

## Words you will meet

- **Impulse response:** what comes out when a single click goes in. It describes a
  filter completely.
- **Taps:** the weights of an FIR filter. They *are* its impulse response.
- **Order:** how many past samples a filter uses. A biquad has order 2.
- **Minimum phase:** as little delay as possible for a given curve. IIR filters
  usually are.
- **Convolution:** running a signal through the taps of an FIR filter.
- **Window:** a fade-in and fade-out applied to a stretch of samples (or taps) before
  an FFT, so that the abrupt ends do not show up as frequencies of their own.
