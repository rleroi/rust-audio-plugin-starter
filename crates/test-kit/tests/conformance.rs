//! The conformance suite must pass good processors and catch broken ones.
//!
//! Every broken processor below has exactly one classic mistake in it.

// A test reports failure by panicking, also from the helper functions of a test file.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use dsp_kit::{
    DelayLine, Event, EventKind, ProcessContext, ProcessSpec, Processor, Smoother, Tail, num_frames,
};
use test_kit::Conformance;

// This crate does not depend on the plugin framework, so it brings its own allocation counter.
test_kit::install_alloc_checker!();

/// Runs the suite and returns the failure report, or `None` if everything passed.
fn report_of(run: impl FnOnce() + std::panic::UnwindSafe) -> Option<String> {
    let panic = std::panic::catch_unwind(run).err()?;
    Some(
        panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|message| (*message).to_owned()))
            .unwrap_or_default(),
    )
}

#[track_caller]
fn assert_caught(report: Option<String>, check: &str) {
    let report = report.unwrap_or_else(|| panic!("expected \"{check}\" to fail, but all passed"));
    assert!(report.contains(check), "expected \"{check}\" to fail, but got:\n{report}");
}

/// Applies a function to every sample. Enough for the stateless cases.
struct PerSample<F>(F);

impl<F: FnMut(f32) -> f32> Processor for PerSample<F> {
    type Settings = ();
    fn prepare(&mut self, _spec: ProcessSpec) {}
    fn reset(&mut self) {}
    fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext<'_>, _: &()) {
        for channel in audio.iter_mut() {
            for sample in channel.iter_mut() {
                *sample = (self.0)(*sample);
            }
        }
    }
}

// --- Good processors ---------------------------------------------------------------------------

/// A correct effect: smoothed gain.
#[derive(Default)]
struct GoodGain {
    gain: Smoother,
}

impl Processor for GoodGain {
    type Settings = f32;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.gain.prepare(spec.sample_rate);
    }

    fn reset(&mut self) {
        self.gain.reset();
    }

    fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext<'_>, gain: &f32) {
        self.gain.set_target(*gain);
        for frame in 0..num_frames(audio) {
            let gain = self.gain.next();
            for channel in audio.iter_mut() {
                channel[frame] *= gain;
            }
        }
    }
}

/// A correct effect with latency: a plain delay that reports it.
#[derive(Default)]
struct GoodLookahead {
    lines: Vec<DelayLine>,
}

impl GoodLookahead {
    const LATENCY: usize = 32;
}

impl Processor for GoodLookahead {
    type Settings = ();

    fn prepare(&mut self, spec: ProcessSpec) {
        self.lines.resize_with(spec.num_channels, DelayLine::new);
        for line in &mut self.lines {
            line.set_max_delay(Self::LATENCY);
        }
    }

    fn reset(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
    }

    fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext<'_>, _: &()) {
        for (channel, line) in audio.iter_mut().zip(&mut self.lines) {
            for sample in channel.iter_mut() {
                let delayed = line.read(Self::LATENCY);
                line.write(*sample);
                *sample = delayed;
            }
        }
    }

    fn latency_samples(&self) -> u32 {
        Self::LATENCY as u32
    }
}

/// A correct (if primitive) instrument: one sine voice with a short fade out.
#[derive(Default)]
struct GoodSynth {
    sample_rate: f32,
    phase: f32,
    frequency: f32,
    level: f32,
    held: Option<u8>,
}

impl GoodSynth {
    fn handle(&mut self, event: &Event) {
        match event.kind {
            EventKind::NoteOn { note, .. } => {
                self.held = Some(note.key);
                self.frequency = note.frequency_hz();
                self.level = 0.5;
            }
            EventKind::NoteOff { note, .. } if self.held == Some(note.key) => self.held = None,
            _ => {}
        }
    }
}

impl Processor for GoodSynth {
    type Settings = ();

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        self.reset();
    }

    fn reset(&mut self) {
        self.phase = 0.0;
        self.level = 0.0;
        self.held = None;
    }

    fn process(&mut self, audio: &mut [&mut [f32]], ctx: &mut ProcessContext<'_>, _: &()) {
        let mut events = ctx.events.iter().peekable();
        for frame in 0..num_frames(audio) {
            while let Some(event) = events.next_if(|event| event.offset as usize <= frame) {
                self.handle(event);
            }
            if self.held.is_none() {
                // Release: fade out quickly, then stop exactly at zero.
                self.level *= 0.995;
                if self.level < 1.0e-5 {
                    self.level = 0.0;
                }
            }
            self.phase = (self.phase + self.frequency / self.sample_rate).fract();
            let sample = (self.phase * std::f32::consts::TAU).sin() * self.level;
            for channel in audio.iter_mut() {
                channel[frame] += sample;
            }
        }
    }

    fn tail(&self) -> Tail {
        if self.level > 0.0 { Tail::Infinite } else { Tail::None }
    }
}

/// A correct MIDI effect: plays every note an octave higher.
#[derive(Default)]
struct GoodOctaver;

impl Processor for GoodOctaver {
    type Settings = ();
    fn prepare(&mut self, _spec: ProcessSpec) {}
    fn reset(&mut self) {}
    fn process(&mut self, _audio: &mut [&mut [f32]], ctx: &mut ProcessContext<'_>, _: &()) {
        for event in ctx.events {
            let mut event = *event;
            if let EventKind::NoteOn { note, .. } | EventKind::NoteOff { note, .. } =
                &mut event.kind
            {
                note.key = note.key.saturating_add(12).min(127);
            }
            ctx.events_out.push(event);
        }
    }
}

#[test]
fn good_processors_pass() {
    Conformance::effect(GoodGain::default)
        .with_settings("unity", 1.0)
        .with_settings("silent", 0.0)
        .with_settings("loud", 8.0)
        .run();
    Conformance::effect(GoodLookahead::default).with_settings("default", ()).run();
    Conformance::instrument(GoodSynth::default).with_settings("default", ()).run();
    Conformance::midi_effect(|| GoodOctaver).with_settings("default", ()).run();
}

// --- Broken processors -------------------------------------------------------------------------

#[test]
fn catches_nan() {
    // The square root of a negative number is NaN. Happens for input above 1.0.
    let report = report_of(|| {
        Conformance::effect(|| PerSample(|x: f32| (1.0 - x * x).sqrt()))
            .with_settings("default", ())
            .run();
    });
    assert_caught(report, "finite output");
}

#[test]
fn catches_block_size_dependence() {
    /// Fades in over every block, so the result depends on where the blocks start.
    struct FadePerBlock;
    impl Processor for FadePerBlock {
        type Settings = ();
        fn prepare(&mut self, _spec: ProcessSpec) {}
        fn reset(&mut self) {}
        fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext<'_>, _: &()) {
            for channel in audio.iter_mut() {
                let length = channel.len() as f32;
                for (frame, sample) in channel.iter_mut().enumerate() {
                    *sample *= frame as f32 / length;
                }
            }
        }
    }

    let report =
        report_of(|| Conformance::effect(|| FadePerBlock).with_settings("default", ()).run());
    assert_caught(report, "same result for every block size");
}

#[test]
fn catches_state_that_survives_reset() {
    /// A low-pass filter that forgets to clear its memory.
    #[derive(Default)]
    struct ForgetfulFilter {
        state: f32,
    }
    impl Processor for ForgetfulFilter {
        type Settings = ();
        fn prepare(&mut self, _spec: ProcessSpec) {}
        fn reset(&mut self) {} // <- the bug
        fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext<'_>, _: &()) {
            for sample in audio[0].iter_mut() {
                self.state += (*sample - self.state) * 0.01;
                *sample = self.state;
            }
        }
    }

    let report = report_of(|| {
        Conformance::effect(ForgetfulFilter::default).with_settings("default", ()).run();
    });
    assert_caught(report, "reset starts from scratch");
}

#[test]
fn catches_denormals() {
    /// Feedback without flushing: decays forever, into ever smaller numbers.
    #[derive(Default)]
    struct Decay {
        state: f32,
    }
    impl Processor for Decay {
        type Settings = ();
        fn prepare(&mut self, _spec: ProcessSpec) {
            self.state = 0.0;
        }
        fn reset(&mut self) {
            self.state = 0.0;
        }
        fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext<'_>, _: &()) {
            for frame in 0..num_frames(audio) {
                self.state = self.state * 0.999 + audio[0][frame];
                for channel in audio.iter_mut() {
                    channel[frame] = self.state;
                }
            }
        }
        fn tail(&self) -> Tail {
            Tail::Infinite
        }
    }

    let report =
        report_of(|| Conformance::effect(Decay::default).with_settings("default", ()).run());
    assert_caught(report, "no denormal numbers");
}

#[test]
fn catches_allocation() {
    /// Remembers every block it has seen, in a growing list.
    #[derive(Default)]
    struct Hoarder {
        history: Vec<f32>,
    }
    impl Processor for Hoarder {
        type Settings = ();
        fn prepare(&mut self, _spec: ProcessSpec) {}
        fn reset(&mut self) {}
        fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext<'_>, _: &()) {
            self.history.extend_from_slice(audio[0]);
        }
    }

    let report =
        report_of(|| Conformance::effect(Hoarder::default).with_settings("default", ()).run());
    assert_caught(report, "no allocation on the audio thread");
}

#[test]
fn catches_a_dishonest_tail() {
    /// An echo that claims to be silent as soon as its input is.
    #[derive(Default)]
    struct Echo {
        line: DelayLine,
    }
    impl Processor for Echo {
        type Settings = ();
        fn prepare(&mut self, _spec: ProcessSpec) {
            self.line.set_max_delay(4_800);
        }
        fn reset(&mut self) {
            self.line.clear();
        }
        fn process(&mut self, audio: &mut [&mut [f32]], _ctx: &mut ProcessContext<'_>, _: &()) {
            for frame in 0..num_frames(audio) {
                let echo = self.line.read(4_800);
                let output = audio[0][frame] + echo * 0.9;
                self.line.write(dsp_kit::math::flush_denormal(output));
                for channel in audio.iter_mut() {
                    channel[frame] = output;
                }
            }
        }
        // The bug: `tail()` is missing, so it reports `Tail::None`.
    }

    let report =
        report_of(|| Conformance::effect(Echo::default).with_settings("default", ()).run());
    assert_caught(report, "honest tail");
}

#[test]
fn catches_wrong_latency() {
    /// Delays the signal but does not tell anyone.
    #[derive(Default)]
    struct SecretDelay(GoodLookahead);
    impl Processor for SecretDelay {
        type Settings = ();
        fn prepare(&mut self, spec: ProcessSpec) {
            self.0.prepare(spec);
        }
        fn reset(&mut self) {
            self.0.reset();
        }
        fn process(&mut self, audio: &mut [&mut [f32]], ctx: &mut ProcessContext<'_>, _: &()) {
            self.0.process(audio, ctx, &());
        }
        // The bug: `latency_samples()` is missing, so it reports 0.
    }

    let report = report_of(|| {
        Conformance::effect(SecretDelay::default).with_settings("default", ()).run();
    });
    assert_caught(report, "honest latency");

    // ...and the check can be switched off for effects where it cannot work.
    Conformance::effect(SecretDelay::default)
        .with_settings("default", ())
        .skip_latency_check()
        .run();
}

#[test]
fn catches_a_silent_instrument_and_a_mute_midi_effect() {
    let report = report_of(|| {
        Conformance::instrument(|| PerSample(|x: f32| x)).with_settings("default", ()).run();
    });
    assert_caught(report, "makes sound");

    let report = report_of(|| {
        Conformance::midi_effect(|| PerSample(|x: f32| x)).with_settings("default", ()).run();
    });
    assert_caught(report, "makes sound");

    Conformance::instrument(|| PerSample(|x: f32| x))
        .with_settings("default", ())
        .allow_silence()
        .run();
}

#[test]
fn catches_panics_and_names_the_settings() {
    /// Assumes blocks are never longer than 100 samples.
    struct SmallScratch;
    impl Processor for SmallScratch {
        type Settings = usize;
        fn prepare(&mut self, _spec: ProcessSpec) {}
        fn reset(&mut self) {}
        fn process(
            &mut self,
            audio: &mut [&mut [f32]],
            _ctx: &mut ProcessContext<'_>,
            scratch_size: &usize,
        ) {
            let scratch = vec![0.0_f32; *scratch_size];
            for (frame, sample) in audio[0].iter_mut().enumerate() {
                *sample += scratch[frame];
            }
        }
    }

    let report = report_of(|| {
        Conformance::effect(|| SmallScratch)
            .with_settings("big enough", 8_192)
            .with_settings("too small", 100)
            .run();
    })
    .expect("should fail");
    assert!(report.contains("the code panicked"), "{report}");
    assert!(report.contains("[settings: \"too small\"]"), "{report}");
}

#[test]
#[should_panic(expected = "no settings to test with")]
fn refuses_to_run_without_settings() {
    Conformance::effect(GoodGain::default).run();
}
