//! Level measurement, and a way to show levels in a GUI without locks.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// The largest absolute sample value in a block.
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, sample| peak.max(sample.abs()))
}

/// The largest absolute sample value across all channels of a block.
pub fn peak_of_channels(audio: &[&mut [f32]]) -> f32 {
    audio.iter().fold(0.0, |loudest, channel| loudest.max(peak(channel)))
}

/// The root-mean-square level of a block: a measure of loudness rather than of peaks.
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_of_squares: f32 = samples.iter().map(|sample| sample * sample).sum();
    (sum_of_squares / samples.len() as f32).sqrt()
}

/// A level that the audio thread reports and the GUI reads.
///
/// The audio thread must never wait for the GUI, so a `Mutex` is out. This uses a single atomic
/// number instead. Clone it to get a second handle to the *same* value: keep one in your
/// processor, give the other to the editor.
///
/// The GUI draws far less often than audio blocks arrive, so the meter remembers the *largest*
/// value reported since the GUI last looked. Short peaks are never missed.
///
/// ```
/// use dsp_kit::Meter;
///
/// let meter = Meter::new();
/// let for_gui = meter.clone();
///
/// meter.report(0.5); // audio thread
/// meter.report(0.2);
/// assert_eq!(for_gui.take(), 0.5); // GUI: largest value since the last read
/// assert_eq!(for_gui.take(), 0.0); // nothing new was reported
/// ```
#[derive(Debug, Clone, Default)]
pub struct Meter {
    // An f32 stored as its bit pattern. For values >= 0 the bit patterns sort the same way as
    // the numbers, so an atomic integer `max` is also a float `max`.
    bits: Arc<AtomicU32>,
}

impl Meter {
    /// Allocates. Create meters when your processor is created, not in `process`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Audio thread: report a level (a non-negative number, sign is ignored). The meter keeps
    /// the largest value until the GUI reads it.
    #[inline]
    pub fn report(&self, level: f32) {
        let level = if level.is_finite() { level.abs() } else { 0.0 };
        self.bits.fetch_max(level.to_bits(), Ordering::Relaxed);
    }

    /// GUI: the largest level reported since the last call, then start over.
    pub fn take(&self) -> f32 {
        f32::from_bits(self.bits.swap(0, Ordering::Relaxed))
    }

    /// The largest level reported since the last [`take`](Self::take), without starting over.
    pub fn peek(&self) -> f32 {
        f32::from_bits(self.bits.load(Ordering::Relaxed))
    }
}

/// A number that the audio thread shows to the GUI: the *latest* value wins.
///
/// Use it for things a display follows as they move: the position of an LFO, the playhead in
/// a sample, the current gain of an envelope. (For levels, where short peaks must not be
/// missed, use a [`Meter`] instead.)
///
/// Like a `Meter`, clone it to get a second handle to the same value.
///
/// ```
/// use dsp_kit::Readout;
///
/// let phase = Readout::new();
/// let for_gui = phase.clone();
///
/// phase.set(0.25); // audio thread, once per block
/// assert_eq!(for_gui.get(), 0.25); // GUI, once per frame
/// ```
#[derive(Debug, Clone, Default)]
pub struct Readout {
    bits: Arc<AtomicU32>,
}

impl Readout {
    /// Allocates. Create readouts when your processor is created, not in `process`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Audio thread: show a new value.
    #[inline]
    pub fn set(&self, value: f32) {
        self.bits.store(value.to_bits(), Ordering::Relaxed);
    }

    /// GUI: the value that was set last. `0.0` if none was.
    pub fn get(&self) -> f32 {
        f32::from_bits(self.bits.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_readout_shows_the_latest_value() {
        let readout = Readout::new();
        let reader = readout.clone();
        assert_eq!(reader.get(), 0.0);
        readout.set(0.75);
        readout.set(-0.5);
        assert_eq!(reader.get(), -0.5);
        assert_eq!(reader.get(), -0.5, "reading does not change it");
    }

    #[test]
    fn peak_and_rms() {
        assert_eq!(peak(&[0.1, -0.8, 0.3]), 0.8);
        assert_eq!(peak(&[]), 0.0);
        assert!((rms(&[1.0, -1.0, 1.0, -1.0]) - 1.0).abs() < 1e-6);
        assert_eq!(rms(&[]), 0.0);

        let (mut left, mut right) = ([0.1, 0.2], [-0.9, 0.0]);
        let audio: [&mut [f32]; 2] = [&mut left, &mut right];
        assert_eq!(peak_of_channels(&audio), 0.9);
    }

    #[test]
    fn meter_keeps_the_maximum_until_taken() {
        let meter = Meter::new();
        let reader = meter.clone();
        meter.report(0.25);
        meter.report(-0.75); // sign is ignored
        meter.report(0.5);
        assert_eq!(reader.peek(), 0.75);
        assert_eq!(reader.take(), 0.75);
        assert_eq!(reader.take(), 0.0);
    }

    #[test]
    fn meter_ignores_garbage() {
        let meter = Meter::new();
        meter.report(f32::NAN);
        meter.report(f32::INFINITY);
        assert_eq!(meter.take(), 0.0);
    }
}
