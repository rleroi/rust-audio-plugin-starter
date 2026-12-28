//! Signals to feed into your DSP: for tests, and for trying a plugin without a DAW.
//!
//! The functions that return a `Vec` allocate, so they are for tests and tools. [`DrumLoop`]
//! is safe on the audio thread.

use crate::math::midi_note_to_hz;
use crate::rng::Rng;
use std::f64::consts::TAU;

/// A sine wave.
pub fn sine(frequency_hz: f32, amplitude: f32, sample_rate: f32, num_samples: usize) -> Vec<f32> {
    let step = TAU * f64::from(frequency_hz) / f64::from(sample_rate);
    (0..num_samples).map(|index| ((index as f64 * step).sin() as f32) * amplitude).collect()
}

/// White noise in `-amplitude..amplitude`. The same seed gives the same noise.
pub fn white_noise(seed: u32, amplitude: f32, num_samples: usize) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    (0..num_samples).map(|_| rng.next_bipolar() * amplitude).collect()
}

/// A single `1.0` followed by silence. Its output shows a system's whole character at once
/// (the "impulse response").
pub fn impulse(num_samples: usize) -> Vec<f32> {
    let mut signal = vec![0.0; num_samples];
    if let Some(first) = signal.first_mut() {
        *first = 1.0;
    }
    signal
}

/// Silence.
pub fn silence(num_samples: usize) -> Vec<f32> {
    vec![0.0; num_samples]
}

/// A constant value ("DC").
pub fn constant(value: f32, num_samples: usize) -> Vec<f32> {
    vec![value; num_samples]
}

/// A sine that glides from `start_hz` to `end_hz`, spending equal time in every octave.
pub fn sweep(
    start_hz: f32,
    end_hz: f32,
    amplitude: f32,
    sample_rate: f32,
    num_samples: usize,
) -> Vec<f32> {
    let ratio = f64::from(end_hz / start_hz);
    let mut phase = 0.0_f64;
    (0..num_samples)
        .map(|index| {
            let progress = index as f64 / num_samples.max(1) as f64;
            let frequency = f64::from(start_hz) * ratio.powf(progress);
            phase += TAU * frequency / f64::from(sample_rate);
            (phase.sin() as f32) * amplitude
        })
        .collect()
}

/// An endless drum-and-bass pattern, synthesized from scratch.
///
/// It has sharp hits (kick, snare, hi-hat) and a sustained bass note, so you can hear what
/// almost any effect does. `cargo xtask dev` feeds it into effects.
///
/// Safe on the audio thread: nothing here allocates.
#[derive(Debug, Clone)]
pub struct DrumLoop {
    sample_rate: f32,
    samples_per_step: f32,
    samples_until_next_step: f32,
    step: usize,
    noise: Rng,

    kick_phase: f32,
    kick_level: f32,
    kick_pitch: f32,
    snare_phase: f32,
    snare_level: f32,
    hat_level: f32,
    hat_lowpass: f32,
    bass_phase: f32,
    bass_level: f32,
    bass_frequency: f32,
    bass_lowpass: f32,

    // How much each envelope shrinks per sample.
    kick_decay: f32,
    kick_pitch_decay: f32,
    snare_decay: f32,
    hat_decay: f32,
    bass_decay: f32,
}

impl DrumLoop {
    const STEPS: usize = 16;
    //                               1 . . . 2 . . . 3 . . . 4 . . .
    const KICK: [u8; Self::STEPS] = [1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    const SNARE: [u8; Self::STEPS] = [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1];
    const HAT: [u8; Self::STEPS] = [2, 0, 1, 0, 2, 0, 1, 1, 2, 0, 1, 0, 2, 0, 1, 0];
    /// MIDI notes, 0 = rest.
    const BASS: [u8; Self::STEPS] = [33, 0, 0, 33, 0, 0, 0, 0, 0, 0, 36, 0, 0, 31, 0, 0];

    pub fn new() -> Self {
        let mut drums = Self {
            sample_rate: 48_000.0,
            samples_per_step: 0.0,
            samples_until_next_step: 0.0,
            step: 0,
            noise: Rng::default(),
            kick_phase: 0.0,
            kick_level: 0.0,
            kick_pitch: 0.0,
            snare_phase: 0.0,
            snare_level: 0.0,
            hat_level: 0.0,
            hat_lowpass: 0.0,
            bass_phase: 0.0,
            bass_level: 0.0,
            bass_frequency: 55.0,
            bass_lowpass: 0.0,
            kick_decay: 0.0,
            kick_pitch_decay: 0.0,
            snare_decay: 0.0,
            hat_decay: 0.0,
            bass_decay: 0.0,
        };
        drums.prepare(48_000.0, 120.0);
        drums
    }

    /// Set the sample rate and tempo, and start the pattern from the top.
    pub fn prepare(&mut self, sample_rate: f32, tempo_bpm: f32) {
        self.sample_rate = sample_rate.max(1.0);
        // Sixteenth notes: four steps per beat.
        self.samples_per_step = self.sample_rate * 60.0 / tempo_bpm.max(1.0) / 4.0;

        // An envelope that falls to 1/e (37%) after `seconds`.
        let decay_per_sample = |seconds: f32| (-1.0 / (seconds * self.sample_rate)).exp();
        self.kick_decay = decay_per_sample(0.14);
        self.kick_pitch_decay = decay_per_sample(0.025);
        self.snare_decay = decay_per_sample(0.07);
        self.hat_decay = decay_per_sample(0.02);
        self.bass_decay = decay_per_sample(0.22);
        self.reset();
    }

    /// Start the pattern from the top.
    pub fn reset(&mut self) {
        self.step = 0;
        self.samples_until_next_step = 0.0;
        self.noise = Rng::default();
        self.kick_phase = 0.0;
        self.kick_level = 0.0;
        self.kick_pitch = 0.0;
        self.snare_phase = 0.0;
        self.snare_level = 0.0;
        self.hat_level = 0.0;
        self.hat_lowpass = 0.0;
        self.bass_phase = 0.0;
        self.bass_level = 0.0;
        self.bass_frequency = 55.0;
        self.bass_lowpass = 0.0;
    }

    fn start_step(&mut self) {
        let step = self.step % Self::STEPS;
        if Self::KICK[step] > 0 {
            self.kick_level = 1.0;
            self.kick_pitch = 1.0;
            self.kick_phase = 0.0;
        }
        if Self::SNARE[step] > 0 {
            self.snare_level = 1.0;
            self.snare_phase = 0.0;
        }
        if Self::HAT[step] > 0 {
            self.hat_level = 0.5 * f32::from(Self::HAT[step]);
        }
        if Self::BASS[step] > 0 {
            self.bass_level = 1.0;
            self.bass_frequency = midi_note_to_hz(f32::from(Self::BASS[step]));
        }
        self.step = (step + 1) % Self::STEPS;
    }

    /// The next sample of the loop (mono), roughly within `-0.8..0.8`.
    pub fn next_sample(&mut self) -> f32 {
        if self.samples_until_next_step <= 0.0 {
            self.samples_until_next_step += self.samples_per_step;
            self.start_step();
        }
        self.samples_until_next_step -= 1.0;

        let tau = std::f32::consts::TAU;
        let noise = self.noise.next_bipolar();

        // Kick: a sine that drops quickly from ~170 Hz to ~50 Hz.
        let kick_frequency = 50.0 + 120.0 * self.kick_pitch;
        self.kick_phase = (self.kick_phase + kick_frequency / self.sample_rate).fract();
        let kick = (self.kick_phase * tau).sin() * self.kick_level;
        self.kick_level *= self.kick_decay;
        self.kick_pitch *= self.kick_pitch_decay;

        // Snare: a burst of noise with a short 190 Hz body.
        self.snare_phase = (self.snare_phase + 190.0 / self.sample_rate).fract();
        let snare = (noise * 0.6 + (self.snare_phase * tau).sin() * 0.4) * self.snare_level;
        self.snare_level *= self.snare_decay;

        // Hi-hat: only the bright part of the noise (noise minus its low-passed self).
        self.hat_lowpass += (noise - self.hat_lowpass) * 0.4;
        let hat = (noise - self.hat_lowpass) * self.hat_level;
        self.hat_level *= self.hat_decay;

        // Bass: a square wave, softened by a low-pass filter.
        self.bass_phase = (self.bass_phase + self.bass_frequency / self.sample_rate).fract();
        let square = if self.bass_phase < 0.5 { 1.0 } else { -1.0 };
        self.bass_lowpass += (square * self.bass_level - self.bass_lowpass) * 0.08;
        let bass = self.bass_lowpass;
        self.bass_level *= self.bass_decay;

        kick * 0.45 + snare * 0.3 + hat * 0.15 + bass * 0.22
    }

    /// Overwrite a block with the loop, the same signal on every channel.
    pub fn fill(&mut self, audio: &mut [&mut [f32]]) {
        let frames = crate::process::num_frames(audio);
        for frame in 0..frames {
            let sample = self.next_sample();
            for channel in audio.iter_mut() {
                channel[frame] = sample;
            }
        }
    }
}

impl Default for DrumLoop {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meter::{peak, rms};

    #[test]
    fn sine_has_the_right_amplitude_and_frequency() {
        let signal = sine(1_000.0, 0.5, 48_000.0, 48_000);
        assert!((peak(&signal) - 0.5).abs() < 1e-3);
        // A 1 kHz sine crosses zero upwards 1000 times per second.
        let upward_crossings =
            signal.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count();
        assert!((999..=1000).contains(&upward_crossings), "{upward_crossings}");
    }

    #[test]
    fn noise_is_reproducible_and_bounded() {
        assert_eq!(white_noise(7, 1.0, 100), white_noise(7, 1.0, 100));
        assert_ne!(white_noise(7, 1.0, 100), white_noise(8, 1.0, 100));
        assert!(peak(&white_noise(7, 0.25, 10_000)) <= 0.25);
    }

    #[test]
    fn impulse_is_one_then_silence() {
        assert_eq!(impulse(4), [1.0, 0.0, 0.0, 0.0]);
        assert!(impulse(0).is_empty());
    }

    #[test]
    fn sweep_stays_within_its_amplitude() {
        let signal = sweep(20.0, 20_000.0, 0.8, 48_000.0, 48_000);
        assert!(peak(&signal) <= 0.8 + 1e-6);
        assert!(rms(&signal) > 0.4);
    }

    #[test]
    fn drum_loop_is_audible_bounded_and_repeats() {
        let mut drums = DrumLoop::new();
        drums.prepare(48_000.0, 120.0);
        // One bar at 120 BPM is two seconds.
        let bar: Vec<f32> = (0..96_000).map(|_| drums.next_sample()).collect();
        assert!(peak(&bar) > 0.3, "peak {}", peak(&bar));
        assert!(peak(&bar) < 1.0, "peak {}", peak(&bar));
        assert!(rms(&bar) > 0.03, "rms {}", rms(&bar));
        assert!(bar.iter().all(|sample| sample.is_finite()));

        // After a reset it plays exactly the same thing again.
        drums.reset();
        let again: Vec<f32> = (0..96_000).map(|_| drums.next_sample()).collect();
        assert_eq!(bar, again);
    }

    #[test]
    fn drum_loop_fills_all_channels_with_the_same_signal() {
        let mut drums = DrumLoop::new();
        let (mut left, mut right) = ([0.0; 256], [0.0; 256]);
        drums.fill(&mut [&mut left, &mut right]);
        assert_eq!(left, right);
        assert!(peak(&left) > 0.0);
    }
}
