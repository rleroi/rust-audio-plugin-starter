//! The sound of the plugin: a delay line per channel, with its output fed back into it.
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.

use dsp_kit::filters::OnePole;
use dsp_kit::math::{flush_denormal, lerp};
use dsp_kit::mix::{DryWet, MixLaw};
use dsp_kit::{
    DelayLine, NoteValue, ProcessContext, ProcessSpec, Processor, Readout, Smoother, Tail,
};

/// The longest delay, in seconds. The delay lines are this long, whatever the settings: memory
/// is set aside once, in `prepare`, never while audio is running.
pub const LONGEST_SECONDS: f32 = 2.0;

/// How long the delay is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Time {
    /// A fixed time in milliseconds.
    Ms(f32),
    /// A note length, in step with the tempo of the song.
    Synced(NoteValue),
}

/// The parameter values for one block of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub time: Time,
    /// How much of each echo goes back into the delay: `0.0` for a single echo, close to
    /// `1.0` for echoes that go on and on.
    pub feedback: f32,
    /// Every echo loses the frequencies above this, in Hz, so later echoes sound duller.
    pub damping_hz: f32,
    /// Echoes alternate between left and right.
    pub ping_pong: bool,
    /// `0.0` is only the original, `1.0` only the echoes.
    pub mix: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            time: Time::Ms(250.0),
            feedback: 0.4,
            damping_hz: 6_000.0,
            ping_pong: false,
            mix: 0.35,
        }
    }
}

#[derive(Debug)]
pub struct Delay {
    sample_rate: f32,
    /// One per channel, left then right. A mono track uses only the first.
    lines: [DelayLine; 2],
    damping: [OnePole; 2],
    /// The delay time in samples. It glides when it changes: jumping to another place in the
    /// delay line would click, gliding there bends the pitch for a moment, like a tape delay.
    delay_samples: Smoother,
    feedback: Smoother,
    /// `0.0` for straight echoes, `1.0` for ping-pong, and a glide between the two.
    ping_pong: Smoother,
    mix: DryWet,
    /// Shows the editor the delay time in seconds, which only the DSP knows when it follows
    /// the tempo of the song.
    shown_seconds: Readout,
}

impl Default for Delay {
    fn default() -> Self {
        Self {
            sample_rate: 0.0,
            lines: [DelayLine::new(), DelayLine::new()],
            damping: [OnePole::new(), OnePole::new()],
            delay_samples: Smoother::linear(150.0),
            feedback: Smoother::linear(20.0),
            ping_pong: Smoother::linear(50.0),
            // Echoes are a different signal than the original, so the mix keeps the loudness
            // constant instead of the amplitude.
            mix: DryWet::new(MixLaw::EqualPower),
            shown_seconds: Readout::new(),
        }
    }
}

impl Delay {
    /// A handle for the editor: the delay time in seconds. Zero until audio has run.
    pub fn seconds(&self) -> Readout {
        self.shown_seconds.clone()
    }
}

/// The delay time for the settings, in seconds.
///
/// A function of its own, so the editor can show the same time that the DSP uses.
pub fn delay_seconds(time: Time, tempo_bpm: f64) -> f32 {
    let mut seconds = match time {
        Time::Ms(ms) => ms / 1000.0,
        Time::Synced(length) => length.seconds(tempo_bpm) as f32,
    };
    // A long note at a slow tempo does not fit in the delay line. Half the time does, and
    // is still in step with the song.
    while seconds > LONGEST_SECONDS {
        seconds /= 2.0;
    }
    seconds.max(0.001)
}

impl Processor for Delay {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        for line in &mut self.lines {
            line.set_max_delay((LONGEST_SECONDS * spec.sample_rate).ceil() as usize);
        }
        self.delay_samples.prepare(spec.sample_rate);
        self.feedback.prepare(spec.sample_rate);
        self.ping_pong.prepare(spec.sample_rate);
        self.mix.prepare(spec, 0);
        self.reset();
    }

    fn reset(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        for damping in &mut self.damping {
            damping.reset();
        }
        self.delay_samples.reset();
        self.feedback.reset();
        self.ping_pong.reset();
        self.mix.reset();
    }

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        let seconds = delay_seconds(settings.time, ctx.transport.tempo_bpm_or_default());
        self.shown_seconds.set(seconds);
        self.delay_samples.set_target(seconds * self.sample_rate);
        self.feedback.set_target(settings.feedback);
        self.ping_pong.set_target(if settings.ping_pong { 1.0 } else { 0.0 });
        for damping in &mut self.damping {
            damping.set_cutoff(settings.damping_hz, self.sample_rate);
        }

        // Keep the original for the mix, then replace the audio by the echoes.
        self.mix.capture(audio);
        let [left_line, right_line] = &mut self.lines;
        let [left_damping, right_damping] = &mut self.damping;

        match audio {
            [left, right, ..] => {
                for (left, right) in left.iter_mut().zip(right.iter_mut()) {
                    let delay = self.delay_samples.next();
                    let feedback = self.feedback.next();
                    let ping_pong = self.ping_pong.next();

                    // 1. What comes out of the delay lines, a little duller every round.
                    let left_echo = left_damping.lowpass(left_line.read_linear(delay));
                    let right_echo = right_damping.lowpass(right_line.read_linear(delay));

                    // 2. What goes in: the input, plus some of what came out.
                    //    Straight: each side feeds itself.
                    //    Ping-pong: the input goes into the left line only, and each side
                    //    feeds the other, so an echo crosses over on every round.
                    let both = 0.5 * (*left + *right);
                    let into_left = lerp(*left, both, ping_pong)
                        + feedback * lerp(left_echo, right_echo, ping_pong);
                    let into_right = lerp(*right, 0.0, ping_pong)
                        + feedback * lerp(right_echo, left_echo, ping_pong);
                    left_line.write(flush_denormal(into_left));
                    right_line.write(flush_denormal(into_right));

                    *left = left_echo;
                    *right = right_echo;
                }
            }
            [mono] => {
                for sample in mono.iter_mut() {
                    let delay = self.delay_samples.next();
                    let feedback = self.feedback.next();
                    self.ping_pong.next(); // nothing to cross over to, but keep it in step

                    let echo = left_damping.lowpass(left_line.read_linear(delay));
                    left_line.write(flush_denormal(*sample + feedback * echo));
                    *sample = echo;
                }
            }
            [] => {}
        }

        self.mix.blend(audio, settings.mix);
    }

    /// How long the echoes go on after the input has stopped.
    fn tail(&self) -> Tail {
        let feedback = self.feedback.target().clamp(0.0, 0.999);
        // The number of rounds until an echo has faded by 90 dB: far below anything audible.
        let faded = dsp_kit::math::db_to_gain(-90.0);
        let rounds = if feedback > 0.0 { (faded.ln() / feedback.ln()).ceil() } else { 0.0 };
        // One round for the first echo, and one to spare for a delay time that is still
        // gliding.
        let samples =
            (rounds + 2.0) * self.delay_samples.target().max(self.delay_samples.current());
        Tail::Samples(samples as u32)
    }
}
