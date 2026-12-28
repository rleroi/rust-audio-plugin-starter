//! Recorded sound: a buffer of samples, and reading from it at any speed.

/// A recording: one or more channels of samples, and the sample rate it was made at.
///
/// It never changes after it is made, so it can be shared between threads behind an `Arc`
/// (see [`handoff`](crate::handoff) for how to get one to the audio thread).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SampleBuffer {
    channels: Vec<Vec<f32>>,
    sample_rate: f32,
}

impl SampleBuffer {
    /// A recording from its channels. They are made equally long (the shorter ones are
    /// padded with silence).
    pub fn new(mut channels: Vec<Vec<f32>>, sample_rate: f32) -> Self {
        let longest = channels.iter().map(Vec::len).max().unwrap_or(0);
        for channel in &mut channels {
            channel.resize(longest, 0.0);
        }
        Self { channels, sample_rate }
    }

    /// A recording with one channel.
    pub fn mono(samples: Vec<f32>, sample_rate: f32) -> Self {
        Self::new(vec![samples], sample_rate)
    }

    /// The length in samples.
    pub fn len(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn num_channels(&self) -> usize {
        self.channels.len()
    }

    /// The sample rate of the recording, in Hz.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// The length in seconds.
    pub fn seconds(&self) -> f32 {
        if self.sample_rate > 0.0 { self.len() as f32 / self.sample_rate } else { 0.0 }
    }

    /// The samples of one channel. A channel that does not exist gives the last one that
    /// does, so asking a mono recording for its right channel just works.
    pub fn channel(&self, index: usize) -> &[f32] {
        match self.channels.get(index).or(self.channels.last()) {
            Some(channel) => channel,
            None => &[],
        }
    }

    /// The value at a position between two samples, on a straight line between them.
    /// Positions outside the recording are silent.
    ///
    /// This is what playing a recording at another speed comes down to: step through it in
    /// steps that are not whole numbers. (A straight line is the simplest way to fill the
    /// gaps. It dulls the highest frequencies a little; smoother curves through four
    /// points do better, at a higher cost.)
    #[inline]
    pub fn read(&self, channel: usize, position: f64) -> f32 {
        let samples = self.channel(channel);
        if position < 0.0 {
            return 0.0;
        }
        let index = position as usize;
        let Some(&here) = samples.get(index) else { return 0.0 };
        let next = samples.get(index + 1).copied().unwrap_or(0.0);
        let fraction = (position - index as f64) as f32;
        here + (next - here) * fraction
    }

    /// How far to step through the recording per output sample, to hear it `semitones`
    /// away from its own pitch at an output rate of `output_sample_rate`.
    pub fn step(&self, semitones: f32, output_sample_rate: f32) -> f64 {
        let speed = f64::from(self.sample_rate) / f64::from(output_sample_rate.max(1.0));
        speed * 2.0_f64.powf(f64::from(semitones) / 12.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_are_made_equally_long() {
        let buffer = SampleBuffer::new(vec![vec![1.0, 2.0, 3.0], vec![4.0]], 48_000.0);
        assert_eq!((buffer.len(), buffer.num_channels()), (3, 2));
        assert_eq!(buffer.channel(1), [4.0, 0.0, 0.0]);
        assert!((buffer.seconds() - 3.0 / 48_000.0).abs() < 1e-9);
        assert!(SampleBuffer::default().is_empty());
        assert_eq!(SampleBuffer::default().seconds(), 0.0);
    }

    #[test]
    fn reading_between_samples_follows_a_straight_line() {
        let buffer = SampleBuffer::mono(vec![0.0, 1.0, 3.0], 48_000.0);
        assert_eq!(buffer.read(0, 0.0), 0.0);
        assert_eq!(buffer.read(0, 0.25), 0.25);
        assert_eq!(buffer.read(0, 1.5), 2.0);
        // Past the last sample the line goes down to silence, and stays there.
        assert_eq!(buffer.read(0, 2.5), 1.5);
        assert_eq!(buffer.read(0, 3.0), 0.0);
        assert_eq!(buffer.read(0, -1.0), 0.0);
        assert_eq!(SampleBuffer::default().read(0, 0.0), 0.0);
    }

    #[test]
    fn a_missing_channel_falls_back_to_the_last_one() {
        let mono = SampleBuffer::mono(vec![0.5, 0.5], 48_000.0);
        assert_eq!(mono.read(1, 0.0), 0.5);
        assert_eq!(mono.channel(7), [0.5, 0.5]);
    }

    #[test]
    fn the_step_follows_pitch_and_sample_rates() {
        let buffer = SampleBuffer::mono(vec![0.0; 10], 44_100.0);
        assert!((buffer.step(0.0, 44_100.0) - 1.0).abs() < 1e-12);
        assert!((buffer.step(12.0, 44_100.0) - 2.0).abs() < 1e-9, "an octave up: twice as fast");
        assert!((buffer.step(-12.0, 88_200.0) - 0.25).abs() < 1e-9);
    }
}
