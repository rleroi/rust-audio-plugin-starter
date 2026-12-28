//! Checks that the DSP of every plugin should pass.
//!
//! These are the mistakes that are easy to make and hard to notice by ear, until a user's
//! project crackles or a DAW crashes. One test in each plugin runs all of them:
//!
//! ```ignore
//! #[test]
//! fn conformance() {
//!     Conformance::effect(MyDsp::default)
//!         .with_settings("default", Settings::default())
//!         .with_settings("everything at maximum", Settings { drive: 1.0, mix: 1.0 })
//!         .run();
//! }
//! ```
//!
//! Give it the settings where things are most likely to go wrong: the extremes.

use crate::host::{Rendered, TestHost};
use crate::measure::{count_denormals, index_of_peak, max_difference, peak};
use crate::no_alloc::{self, Checker};
use dsp_kit::{Event, EventKind, Processor, Tail, Transport, signals};
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};

const SAMPLE_RATE: f32 = 48_000.0;
/// Output below this level (-80 dB) counts as silence.
const SILENCE: f32 = 1.0e-4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Effect,
    Instrument,
    MidiEffect,
}

enum Outcome {
    Pass,
    Skip(String),
    Fail(String),
}

struct Check<'a, S> {
    name: &'static str,
    why: &'static str,
    run: Box<dyn Fn(&S) -> Outcome + 'a>,
    /// Only run for the first settings case.
    first_case_only: bool,
}

/// One failed check, with every settings case it failed for.
struct Problem<'a> {
    name: &'static str,
    why: &'static str,
    failures: Vec<(&'a str, String)>,
}

/// A set of checks for a [`Processor`]. See the [module documentation](self).
pub struct Conformance<P: Processor> {
    make: Box<dyn Fn() -> P>,
    kind: Kind,
    cases: Vec<(String, P::Settings)>,
    tolerance: f32,
    check_latency: bool,
    expect_output: bool,
}

impl<P: Processor> Conformance<P> {
    /// Checks for an audio effect. `make` creates a fresh processor, e.g. `MyDsp::default`.
    pub fn effect(make: impl Fn() -> P + 'static) -> Self {
        Self::new(Kind::Effect, make)
    }

    /// Checks for an instrument: it receives notes and silence, and makes sound.
    pub fn instrument(make: impl Fn() -> P + 'static) -> Self {
        Self::new(Kind::Instrument, make)
    }

    /// Checks for a MIDI effect: it receives notes and sends events.
    pub fn midi_effect(make: impl Fn() -> P + 'static) -> Self {
        Self::new(Kind::MidiEffect, make)
    }

    fn new(kind: Kind, make: impl Fn() -> P + 'static) -> Self {
        Self {
            make: Box::new(make),
            kind,
            cases: Vec::new(),
            tolerance: 1.0e-6,
            check_latency: true,
            expect_output: true,
        }
    }

    /// Add a set of parameter values to run all checks with. Add the defaults and the extremes.
    #[must_use]
    pub fn with_settings(mut self, name: &str, settings: P::Settings) -> Self {
        self.cases.push((name.to_owned(), settings));
        self
    }

    /// How far two renders may differ per sample and still count as "the same".
    /// The default is `0.000001`.
    #[must_use]
    pub fn tolerance(mut self, tolerance: f32) -> Self {
        self.tolerance = tolerance;
        self
    }

    /// Do not compare the reported latency against a measurement.
    ///
    /// The measurement sends a single click through the effect and looks at when the loudest
    /// output sample arrives. That cannot work for effects without a direct path, such as a
    /// 100% wet delay.
    #[must_use]
    pub fn skip_latency_check(mut self) -> Self {
        self.check_latency = false;
        self
    }

    /// Do not require the first settings case to produce sound (instruments) or events (MIDI
    /// effects).
    #[must_use]
    pub fn allow_silence(mut self) -> Self {
        self.expect_output = false;
        self
    }

    /// Run every check with every settings case. Panics with a report if anything fails.
    pub fn run(self) {
        assert!(
            !self.cases.is_empty(),
            "no settings to test with: add at least one `.with_settings(\"default\", ...)`"
        );

        let checks = self.checks();
        let mut problems: Vec<Problem<'_>> = Vec::new();
        let mut skipped = Vec::new();

        for (case_index, (case_name, settings)) in self.cases.iter().enumerate() {
            for check in &checks {
                if check.first_case_only && case_index > 0 {
                    continue;
                }
                let outcome = catch_unwind(AssertUnwindSafe(|| (check.run)(settings)))
                    .unwrap_or_else(|panic| {
                        Outcome::Fail(format!(
                            "the code panicked: {}. A panic on the audio thread takes the whole \
                             DAW down, so DSP code must handle every input.",
                            panic_message(&panic)
                        ))
                    });
                match outcome {
                    Outcome::Pass => {}
                    Outcome::Skip(reason) => {
                        let note = format!("{}: {reason}", check.name);
                        if !skipped.contains(&note) {
                            skipped.push(note);
                        }
                    }
                    Outcome::Fail(message) => {
                        // Group by check, so the explanation is printed once per kind of problem.
                        let failure = (case_name.as_str(), message);
                        match problems.iter_mut().find(|problem| problem.name == check.name) {
                            Some(problem) => problem.failures.push(failure),
                            None => problems.push(Problem {
                                name: check.name,
                                why: check.why,
                                failures: vec![failure],
                            }),
                        }
                    }
                }
            }
        }

        for note in &skipped {
            println!("conformance check skipped - {note}");
        }
        if problems.is_empty() {
            return;
        }

        let mut report = format!("\nDSP conformance: {} problem(s) found.\n", problems.len());
        for (number, problem) in problems.iter().enumerate() {
            let _ = write!(report, "\n{}. {}\n", number + 1, problem.name);
            for (case_name, message) in &problem.failures {
                let _ = writeln!(report, "   [settings: \"{case_name}\"] {message}");
            }
            let _ = writeln!(report, "   Why it matters: {}", problem.why);
        }
        panic!("{report}");
    }

    fn checks(&self) -> Vec<Check<'_, P::Settings>> {
        vec![
            Check {
                name: "finite output",
                why: "A NaN or an infinity spreads through everything that follows and can \
                      damage speakers. Look for divisions by zero, `sqrt` or `ln` of negative \
                      numbers, and filters that become unstable at extreme settings.",
                run: Box::new(|settings| self.check_finite(settings)),
                first_case_only: false,
            },
            Check {
                name: "same result for every block size",
                why: "A host may slice the audio into blocks of any size and changes that all \
                      the time. The result must not depend on it. Typical causes: updating \
                      something once per block instead of once per sample, or state that is not \
                      carried over from one block to the next.",
                run: Box::new(|settings| self.check_block_sizes(settings)),
                first_case_only: false,
            },
            Check {
                name: "reset starts from scratch",
                why: "`reset()` must clear everything the processor remembers (delay lines, \
                      filter memory, envelopes, phases), and `prepare()` must leave it freshly \
                      reset. Otherwise old sound leaks into the next playback.",
                run: Box::new(|settings| self.check_reset(settings)),
                first_case_only: false,
            },
            Check {
                name: "no denormal numbers",
                why: "Feedback paths decay to numbers so small that some CPUs become up to 100 \
                      times slower. Wrap the value you feed back in \
                      `dsp_kit::math::flush_denormal(..)`.",
                run: Box::new(|settings| self.check_denormals(settings)),
                first_case_only: false,
            },
            Check {
                name: "no allocation on the audio thread",
                why: "Allocating memory takes an unpredictable amount of time and causes \
                      dropouts. Do it in `prepare()` instead. To find the line, run \
                      `cargo xtask dev <plugin>`: a debug build stops with a backtrace at the \
                      first allocation.",
                run: Box::new(|settings| self.check_allocations(settings)),
                first_case_only: false,
            },
            Check {
                name: "honest tail",
                why: "Hosts stop calling a plugin once it says it is done. Return \
                      `Tail::Samples(n)` or `Tail::Infinite` from `tail()` for as long as there \
                      is sound left to come out.",
                run: Box::new(|settings| self.check_tail(settings)),
                first_case_only: false,
            },
            Check {
                name: "honest latency",
                why: "The host shifts all other tracks by the latency you report. A wrong value \
                      puts the plugin out of time with the rest of the song. If this effect has \
                      no direct path for a click (a 100% wet delay, for example), add \
                      `.skip_latency_check()`.",
                run: Box::new(|settings| self.check_latency(settings)),
                first_case_only: false,
            },
            Check {
                name: "makes sound",
                why: "With notes held, an instrument should produce audio and a MIDI effect \
                      should send events. If silence is expected with these settings, put \
                      another settings case first or add `.allow_silence()`.",
                run: Box::new(|settings| self.check_output(settings)),
                first_case_only: true,
            },
        ]
    }

    // --- Test material ---------------------------------------------------------------------

    /// The host and input for the standard half-second test program.
    fn program(
        &self,
        sample_rate: f32,
        num_channels: usize,
        block_sizes: &[usize],
    ) -> (TestHost, Vec<Vec<f32>>) {
        let host = TestHost::new(sample_rate, 64)
            .with_block_sizes(block_sizes)
            .with_transport(Transport::playing_at(120.0));
        match self.kind {
            Kind::Effect => {
                let input = effect_input(sample_rate, num_channels);
                let sidechain = effect_input(sample_rate, 2).into_iter().rev().collect();
                (host.with_sidechain(sidechain), input)
            }
            Kind::Instrument | Kind::MidiEffect => {
                let num_frames = (0.5 * sample_rate) as usize;
                (
                    host.with_events(note_events(sample_rate)),
                    crate::silence(num_channels, num_frames),
                )
            }
        }
    }

    fn render_program(
        &self,
        processor: &mut P,
        settings: &P::Settings,
        sample_rate: f32,
        num_channels: usize,
        block_sizes: &[usize],
    ) -> Rendered {
        let (host, input) = self.program(sample_rate, num_channels, block_sizes);
        host.render(processor, settings, &input)
    }

    /// Leave a processor in a thoroughly used state: loud input, notes still held.
    fn make_dirty(&self, processor: &mut P, settings: &P::Settings) {
        let num_frames = (0.2 * SAMPLE_RATE) as usize;
        let host = TestHost::new(SAMPLE_RATE, 64).with_transport(Transport::playing_at(97.0));
        match self.kind {
            Kind::Effect => {
                let noise = signals::white_noise(5, 1.0, num_frames);
                host.render(processor, settings, &crate::on_all_channels(&noise, 2));
            }
            Kind::Instrument | Kind::MidiEffect => {
                let held = vec![
                    Event::note_on(0, 50, 1.0),
                    Event::note_on(100, 57, 0.7),
                    Event::note_on(3_000, 62, 0.9),
                ];
                host.with_events(held).render(processor, settings, &crate::silence(2, num_frames));
            }
        }
    }

    // --- The checks ------------------------------------------------------------------------

    fn check_finite(&self, settings: &P::Settings) -> Outcome {
        for sample_rate in [44_100.0, 48_000.0, 96_000.0] {
            for num_channels in [1, 2] {
                let mut processor = (self.make)();
                let output = self.render_program(
                    &mut processor,
                    settings,
                    sample_rate,
                    num_channels,
                    &[64, 0, 37],
                );
                if let Some(problem) = first_non_finite(&output.audio) {
                    return Outcome::Fail(format!(
                        "at {sample_rate} Hz with {num_channels} channel(s): {problem}"
                    ));
                }
            }
        }

        if self.kind == Kind::Effect {
            let num_frames = (0.25 * SAMPLE_RATE) as usize;
            let nasty_inputs = [
                ("very loud noise", signals::white_noise(21, 8.0, num_frames)),
                ("a constant value (DC)", signals::constant(1.0, num_frames)),
                ("extremely quiet noise", signals::white_noise(22, 1.0e-30, num_frames)),
                ("silence", signals::silence(num_frames)),
            ];
            for (name, signal) in nasty_inputs {
                let mut processor = (self.make)();
                let output = TestHost::new(SAMPLE_RATE, 64).render(
                    &mut processor,
                    settings,
                    &crate::on_all_channels(&signal, 2),
                );
                if let Some(problem) = first_non_finite(&output.audio) {
                    return Outcome::Fail(format!("with {name} as input: {problem}"));
                }
            }
        }
        Outcome::Pass
    }

    fn check_block_sizes(&self, settings: &P::Settings) -> Outcome {
        let reference = self.render_program(&mut (self.make)(), settings, SAMPLE_RATE, 2, &[64]);

        let other_slicings: [&[usize]; 3] = [&[1], &[512], &[13, 0, 127, 64, 3]];
        for block_sizes in other_slicings {
            let other =
                self.render_program(&mut (self.make)(), settings, SAMPLE_RATE, 2, block_sizes);
            if let Some(difference) = describe_difference(&reference, &other, self.tolerance) {
                return Outcome::Fail(format!(
                    "blocks of {block_sizes:?} samples give a different result than blocks of \
                     64: {difference}"
                ));
            }
        }
        Outcome::Pass
    }

    fn check_reset(&self, settings: &P::Settings) -> Outcome {
        let fresh = self.render_program(&mut (self.make)(), settings, SAMPLE_RATE, 2, &[64]);
        let (host, input) = self.program(SAMPLE_RATE, 2, &[64]);

        let mut used = (self.make)();
        self.make_dirty(&mut used, settings);
        used.reset();
        let after_reset = host.render_more(&mut used, settings, &input);
        if let Some(difference) = describe_difference(&fresh, &after_reset, self.tolerance) {
            return Outcome::Fail(format!(
                "after `reset()`, a used processor sounds different from a new one: {difference}"
            ));
        }

        self.make_dirty(&mut used, settings);
        let after_prepare = host.render(&mut used, settings, &input);
        if let Some(difference) = describe_difference(&fresh, &after_prepare, self.tolerance) {
            return Outcome::Fail(format!(
                "after a second `prepare()`, a used processor sounds different from a new one: \
                 {difference}"
            ));
        }
        Outcome::Pass
    }

    fn check_denormals(&self, settings: &P::Settings) -> Outcome {
        // A short burst of sound, then two seconds for everything to die away.
        let burst = (0.1 * SAMPLE_RATE) as usize;
        let num_frames = burst + (2.0 * SAMPLE_RATE) as usize;
        let host = TestHost::new(SAMPLE_RATE, 64).with_transport(Transport::playing_at(120.0));

        let mut processor = (self.make)();
        let output = match self.kind {
            Kind::Effect => {
                let mut signal = signals::silence(num_frames);
                signal[..burst].copy_from_slice(&signals::white_noise(31, 0.5, burst));
                host.render(&mut processor, settings, &crate::on_all_channels(&signal, 2))
            }
            Kind::Instrument | Kind::MidiEffect => {
                let notes = vec![Event::note_on(0, 60, 1.0), Event::note_off(burst as u32, 60)];
                host.with_events(notes).render(
                    &mut processor,
                    settings,
                    &crate::silence(2, num_frames),
                )
            }
        };

        let denormals: usize = output.audio.iter().map(|channel| count_denormals(channel)).sum();
        if denormals > 0 {
            return Outcome::Fail(format!(
                "{denormals} output samples are denormal numbers while the sound dies away"
            ));
        }
        Outcome::Pass
    }

    fn check_allocations(&self, settings: &P::Settings) -> Outcome {
        match no_alloc::checker() {
            Checker::Active => {}
            Checker::Unavailable => {
                return Outcome::Skip("allocations can only be counted in debug builds".into());
            }
            Checker::NotInstalled => {
                return Outcome::Fail(
                    "allocations cannot be counted, because the counting allocator is not part \
                     of this test binary. Add `test_kit::install_alloc_checker!();` at the top \
                     of this test file."
                        .into(),
                );
            }
        }

        let (host, input) = self.program(SAMPLE_RATE, 2, &[64, 0, 37]);
        let mut processor = (self.make)();
        processor.prepare(host.spec(2));

        let ((), reset_count) = no_alloc::count_allocations(|| processor.reset());
        if reset_count.unwrap_or(0) > 0 {
            return Outcome::Fail("`reset()` allocated or freed memory".into());
        }
        let (_, process_count) = host.render_counting_allocations(&mut processor, settings, &input);
        if process_count.unwrap_or(0) > 0 {
            return Outcome::Fail("`process()` allocated or freed memory".into());
        }
        Outcome::Pass
    }

    fn check_tail(&self, settings: &P::Settings) -> Outcome {
        if self.kind == Kind::MidiEffect {
            return Outcome::Pass;
        }
        let (host, input) = self.program(SAMPLE_RATE, 2, &[64]);
        let mut processor = (self.make)();
        host.render(&mut processor, settings, &input);

        // The program ends in silence. From here on nothing goes in any more.
        let quiet = TestHost::new(SAMPLE_RATE, 64).with_transport(Transport::playing_at(120.0));
        let reported = processor.tail();
        let tail_samples = match reported {
            Tail::Infinite => return Outcome::Pass,
            Tail::None => 0,
            Tail::Samples(samples) => samples as usize,
        };
        let longest_wait = (30.0 * SAMPLE_RATE) as usize;
        let wait = tail_samples + processor.latency_samples() as usize;
        if wait > longest_wait {
            return Outcome::Skip(format!(
                "a tail of {:.0} seconds takes too long to wait for; test with settings that \
                 ring out sooner to have it checked",
                wait as f32 / SAMPLE_RATE
            ));
        }
        if wait > 0 {
            quiet.render_more(&mut processor, settings, &crate::silence(2, wait));
        }

        let quarter_second = (0.25 * SAMPLE_RATE) as usize;
        let after = quiet.render_more(&mut processor, settings, &crate::silence(2, quarter_second));
        let level = after.audio.iter().map(|channel| peak(channel)).fold(0.0, f32::max);
        if level > SILENCE {
            return Outcome::Fail(format!(
                "`tail()` returned {reported:?}, but after that there was still sound coming \
                 out ({:.1} dB)",
                dsp_kit::math::gain_to_db(level)
            ));
        }
        Outcome::Pass
    }

    fn check_latency(&self, settings: &P::Settings) -> Outcome {
        if self.kind != Kind::Effect || !self.check_latency {
            return Outcome::Pass;
        }
        // One click, late enough that all parameter smoothing has settled.
        let click_at = 2_000;
        let mut signal = signals::silence((0.5 * SAMPLE_RATE) as usize);
        signal[click_at] = 1.0;

        let mut processor = (self.make)();
        let output = TestHost::new(SAMPLE_RATE, 64)
            .with_transport(Transport::playing_at(120.0))
            .render(&mut processor, settings, &crate::on_all_channels(&signal, 2));

        let reported = processor.latency_samples();
        if reported > processor.max_latency_samples() {
            return Outcome::Fail(format!(
                "`latency_samples()` returned {reported}, more than `max_latency_samples()` \
                 ({})",
                processor.max_latency_samples()
            ));
        }
        let Some(peak_at) = index_of_peak(&output.audio[0]) else {
            // Nothing came out (the settings mute the effect): nothing to measure.
            return Outcome::Pass;
        };
        let measured = peak_at as i64 - click_at as i64;
        if measured != i64::from(reported) {
            return Outcome::Fail(format!(
                "`latency_samples()` returned {reported}, but a click came out {measured} \
                 samples after it went in"
            ));
        }
        Outcome::Pass
    }

    fn check_output(&self, settings: &P::Settings) -> Outcome {
        if !self.expect_output {
            return Outcome::Pass;
        }
        match self.kind {
            Kind::Effect => Outcome::Pass,
            Kind::Instrument => {
                let output =
                    self.render_program(&mut (self.make)(), settings, SAMPLE_RATE, 2, &[64]);
                let level = output.audio.iter().map(|channel| peak(channel)).fold(0.0, f32::max);
                if level < 1.0e-3 {
                    Outcome::Fail("notes were played, but no sound came out".into())
                } else {
                    Outcome::Pass
                }
            }
            Kind::MidiEffect => {
                let output =
                    self.render_program(&mut (self.make)(), settings, SAMPLE_RATE, 2, &[64]);
                if output.events.is_empty() {
                    Outcome::Fail(
                        "notes were held while the song was playing, but no events were sent"
                            .into(),
                    )
                } else {
                    Outcome::Pass
                }
            }
        }
    }
}

/// Half a second of test material for effects: noise, a sine, silence, a click, silence.
/// Every channel is a little different, to catch state that is accidentally shared.
fn effect_input(sample_rate: f32, num_channels: usize) -> Vec<Vec<f32>> {
    let at = |seconds: f32| (seconds * sample_rate) as usize;
    (0..num_channels)
        .map(|channel| {
            let mut signal = signals::silence(at(0.5));

            let noise = signals::white_noise(channel as u32 + 11, 0.5, at(0.1));
            signal[..noise.len()].copy_from_slice(&noise);

            let polarity = if channel % 2 == 0 { 1.0 } else { -1.0 };
            let sine = signals::sine(220.0, 0.8 * polarity, sample_rate, at(0.1));
            signal[at(0.1)..at(0.1) + sine.len()].copy_from_slice(&sine);

            signal[at(0.25)] = 1.0;
            signal
        })
        .collect()
}

/// A short performance for instruments and MIDI effects: a chord, a repeated key, a pitch bend,
/// overlapping releases. Everything is released after 0.3 seconds.
fn note_events(sample_rate: f32) -> Vec<Event> {
    let at = |seconds: f32| (seconds * sample_rate) as u32;
    let bend = |seconds: f32, value: f32| {
        Event::new(at(seconds), EventKind::PitchBend { channel: 0, value })
    };
    vec![
        Event::note_on(at(0.0), 60, 0.8),
        Event::note_on(at(0.01), 64, 0.6),
        Event::note_on(at(0.05), 67, 1.0),
        bend(0.08, 0.5),
        Event::note_on(at(0.10), 60, 0.9), // the same key again while it is still held
        bend(0.12, 0.0),
        Event::note_off(at(0.15), 60),
        Event::note_off(at(0.15), 64),
        Event::note_on(at(0.16), 72, 1.0),
        Event::note_off(at(0.25), 67),
        Event::note_off(at(0.30), 72),
    ]
}

fn first_non_finite(audio: &[Vec<f32>]) -> Option<String> {
    for (channel, samples) in audio.iter().enumerate() {
        if let Some(frame) = samples.iter().position(|sample| !sample.is_finite()) {
            return Some(format!("sample {frame} of channel {channel} is {}", samples[frame]));
        }
    }
    None
}

fn describe_difference(expected: &Rendered, actual: &Rendered, tolerance: f32) -> Option<String> {
    match max_difference(&expected.audio, &actual.audio) {
        Err(shape) => return Some(shape),
        Ok(difference) if difference.amount > tolerance => {
            return Some(format!(
                "the audio differs by {:.6} at sample {} of channel {}",
                difference.amount, difference.frame, difference.channel
            ));
        }
        Ok(_) => {}
    }
    if expected.events != actual.events {
        let position = expected
            .events
            .iter()
            .zip(&actual.events)
            .position(|(a, b)| a != b)
            .unwrap_or(expected.events.len().min(actual.events.len()));
        return Some(format!(
            "the events that were sent differ, starting at event number {position} \
             ({} events versus {})",
            expected.events.len(),
            actual.events.len()
        ));
    }
    None
}

fn panic_message(panic: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = panic.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = panic.downcast_ref::<String>() {
        message.clone()
    } else {
        "(no message)".to_owned()
    }
}
