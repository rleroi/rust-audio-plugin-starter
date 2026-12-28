//! A delay line: remembers the recent past of a signal.
//!
//! The foundation of echoes, choruses, flangers, reverbs, lookahead and latency compensation.

/// A ring buffer that you write one sample into and read older samples from.
///
/// The usual loop, once per sample - **read first, then write**:
///
/// ```
/// use dsp_kit::DelayLine;
///
/// let mut line = DelayLine::new();
/// line.set_max_delay(100); // allocates: do this in `prepare`
///
/// let mut output = Vec::new();
/// for input in [1.0, 2.0, 3.0, 4.0, 5.0] {
///     let delayed = line.read(2); // the input from 2 samples ago
///     line.write(input);
///     output.push(delayed);
/// }
/// assert_eq!(output, [0.0, 0.0, 1.0, 2.0, 3.0]);
/// ```
///
/// For an echo, write `input + delayed * feedback` instead of just `input`.
#[derive(Debug, Clone, Default)]
pub struct DelayLine {
    buffer: Vec<f32>,
    /// Where the next sample goes.
    write: usize,
    /// Buffer length minus one. The length is a power of two, so `index & mask` wraps around.
    mask: usize,
    max_delay: usize,
}

impl DelayLine {
    /// An empty delay line. Call [`set_max_delay`](Self::set_max_delay) before using it.
    pub const fn new() -> Self {
        Self { buffer: Vec::new(), write: 0, mask: 0, max_delay: 0 }
    }

    /// Make room for delays of up to `max_delay` samples, and clear the line.
    ///
    /// Allocates, so call it from `prepare`, never from `process`.
    pub fn set_max_delay(&mut self, max_delay: usize) {
        // A few extra samples so interpolated reads near the maximum stay inside the buffer.
        let length = (max_delay + 4).next_power_of_two();
        self.buffer.clear();
        self.buffer.resize(length, 0.0);
        self.mask = length - 1;
        self.write = 0;
        self.max_delay = max_delay;
    }

    /// The longest delay this line can produce, in samples.
    pub fn max_delay(&self) -> usize {
        self.max_delay
    }

    /// Fill the line with silence. Does not allocate.
    pub fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    /// Store one sample.
    #[inline]
    pub fn write(&mut self, sample: f32) {
        if let Some(slot) = self.buffer.get_mut(self.write) {
            *slot = sample;
            self.write = (self.write + 1) & self.mask;
        }
    }

    /// The sample written `delay` samples ago, when called *before* this sample's
    /// [`write`](Self::write). `delay` is clamped to `1..=max_delay`.
    #[inline]
    pub fn read(&self, delay: usize) -> f32 {
        let delay = delay.clamp(1, self.max_delay.max(1));
        self.at(delay)
    }

    /// Like [`read`](Self::read), for delays that are not a whole number of samples. Blends the
    /// two nearest samples.
    ///
    /// Cheap, and good for modulated delays (chorus, flanger). Slightly dulls high frequencies.
    #[inline]
    pub fn read_linear(&self, delay: f32) -> f32 {
        let delay = delay.clamp(1.0, self.max_delay.max(1) as f32);
        let whole = delay as usize;
        let fraction = delay - whole as f32;
        let newer = self.at(whole);
        let older = self.at(whole + 1);
        newer + (older - newer) * fraction
    }

    /// Like [`read_linear`](Self::read_linear) but smoother: fits a curve through the four
    /// nearest samples (Catmull-Rom). Costs a little more, keeps more high frequencies.
    #[inline]
    pub fn read_cubic(&self, delay: f32) -> f32 {
        let delay = delay.clamp(1.0, self.max_delay.max(1) as f32);
        let whole = delay as usize;
        let t = delay - whole as f32;
        // Four neighbours, from newest to oldest. `p1` and `p2` surround the read position.
        let p0 = self.at(whole.saturating_sub(1).max(1));
        let p1 = self.at(whole);
        let p2 = self.at(whole + 1);
        let p3 = self.at(whole + 2);

        let a = -0.5 * p0 + 1.5 * p1 - 1.5 * p2 + 0.5 * p3;
        let b = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
        let c = -0.5 * p0 + 0.5 * p2;
        ((a * t + b) * t + c) * t + p1
    }

    /// The sample `delay` positions before the write position. Returns silence for an empty line.
    #[inline]
    fn at(&self, delay: usize) -> f32 {
        let index = self.write.wrapping_sub(delay) & self.mask;
        self.buffer.get(index).copied().unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feed a ramp 0, 1, 2, ... so the value read tells us exactly how old it is.
    fn ramp_line(max_delay: usize, written: usize) -> DelayLine {
        let mut line = DelayLine::new();
        line.set_max_delay(max_delay);
        for index in 0..written {
            line.write(index as f32);
        }
        line
    }

    #[test]
    fn read_returns_the_sample_from_delay_samples_ago() {
        // 50 samples written (0..=49). Before writing sample 50, "1 sample ago" is 49.
        let line = ramp_line(32, 50);
        assert_eq!(line.read(1), 49.0);
        assert_eq!(line.read(10), 40.0);
        assert_eq!(line.read(32), 18.0);
    }

    #[test]
    fn delay_is_clamped_to_the_valid_range() {
        let line = ramp_line(32, 50);
        assert_eq!(line.read(0), line.read(1));
        assert_eq!(line.read(1000), line.read(32));
        assert_eq!(line.read_linear(0.0), line.read(1));
        assert_eq!(line.read_linear(1000.0), line.read(32));
    }

    #[test]
    fn linear_read_blends_neighbours() {
        let line = ramp_line(32, 50);
        assert!((line.read_linear(10.5) - 39.5).abs() < 1e-6);
        assert!((line.read_linear(10.0) - 40.0).abs() < 1e-6);
        assert!((line.read_linear(10.25) - 39.75).abs() < 1e-6);
    }

    #[test]
    fn cubic_read_is_exact_on_a_straight_line() {
        // Catmull-Rom reproduces straight lines exactly, and our ramp is one.
        let line = ramp_line(32, 50);
        for delay in [2.0, 2.3, 10.5, 17.9, 30.0] {
            let expected = 50.0 - delay;
            assert!((line.read_cubic(delay) - expected).abs() < 1e-4, "delay {delay}");
        }
    }

    #[test]
    fn whole_range_works_after_wrapping_many_times() {
        let line = ramp_line(100, 10_000);
        assert_eq!(line.read(1), 9_999.0);
        assert_eq!(line.read(100), 9_900.0);
    }

    #[test]
    fn clear_silences_the_line_without_changing_its_size() {
        let mut line = ramp_line(32, 50);
        line.clear();
        assert_eq!(line.max_delay(), 32);
        assert_eq!(line.read(1), 0.0);
        assert_eq!(line.read(32), 0.0);
    }

    #[test]
    fn an_unprepared_line_is_silent_and_does_not_panic() {
        let mut line = DelayLine::new();
        line.write(1.0);
        assert_eq!(line.read(1), 0.0);
        assert_eq!(line.read_linear(3.5), 0.0);
        assert_eq!(line.read_cubic(3.5), 0.0);
    }
}
