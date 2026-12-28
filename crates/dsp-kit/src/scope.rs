//! Showing audio to the GUI: the most recent stretch of a signal.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// The latest samples of a signal, written by the audio thread and read by the GUI.
///
/// For oscilloscopes, spectrum analyzers and anything else that draws the sound itself.
/// Clone it to get a second handle to the *same* recording: keep one in your processor, give
/// the other to the editor.
///
/// ```
/// use dsp_kit::Scope;
///
/// let scope = Scope::new(1024); // remembers the last 1024 samples. Allocates.
/// let for_gui = scope.clone();
///
/// // Audio thread:
/// for sample in [0.1, 0.2, 0.3] {
///     scope.write(sample);
/// }
///
/// // GUI: the two most recent samples, oldest first.
/// let mut latest = [0.0; 2];
/// for_gui.read_latest(&mut latest);
/// assert_eq!(latest, [0.2, 0.3]);
/// ```
///
/// Neither side ever waits for the other: there is no lock. The price is that a read which
/// happens during a write can see a mix of older and newer samples. A display does not mind
/// (the next frame is right again), but do not use this to pass audio that will be *heard*.
#[derive(Debug, Clone)]
pub struct Scope {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    /// The samples, each an `f32` stored as its bit pattern.
    samples: Vec<AtomicU32>,
    /// How many samples have been written so far.
    written: AtomicUsize,
    /// Length minus one. The length is a power of two, so `index & mask` wraps around.
    mask: usize,
}

impl Scope {
    /// A scope that remembers at least the last `capacity` samples. Allocates: create it
    /// when your processor is created.
    pub fn new(capacity: usize) -> Self {
        let length = capacity.max(1).next_power_of_two();
        let samples = (0..length).map(|_| AtomicU32::new(0)).collect();
        Self {
            shared: Arc::new(Shared { samples, written: AtomicUsize::new(0), mask: length - 1 }),
        }
    }

    /// How many samples it remembers.
    pub fn capacity(&self) -> usize {
        self.shared.samples.len()
    }

    /// Audio thread: add one sample.
    #[inline]
    pub fn write(&self, sample: f32) {
        let written = self.shared.written.load(Ordering::Relaxed);
        self.store(written, sample);
        self.shared.written.store(written.wrapping_add(1), Ordering::Release);
    }

    /// Audio thread: add a block of audio, with all its channels mixed into one.
    pub fn write_mono(&self, audio: &[&mut [f32]]) {
        let frames = audio.first().map_or(0, |channel| channel.len());
        let scale = 1.0 / audio.len().max(1) as f32;
        let written = self.shared.written.load(Ordering::Relaxed);
        for frame in 0..frames {
            let sum: f32 = audio.iter().map(|channel| channel[frame]).sum();
            self.store(written.wrapping_add(frame), sum * scale);
        }
        self.shared.written.store(written.wrapping_add(frames), Ordering::Release);
    }

    /// GUI: copy the most recent samples into `into`, oldest first. Samples from before
    /// anything was written are zero.
    ///
    /// Returns how many samples have been written in total, so you can tell whether
    /// anything new has arrived since last time.
    pub fn read_latest(&self, into: &mut [f32]) -> usize {
        let written = self.shared.written.load(Ordering::Acquire);
        let count = into.len().min(self.capacity());
        let skipped = into.len() - count;
        into[..skipped].fill(0.0);
        for (offset, slot) in into[skipped..].iter_mut().enumerate() {
            let index = written.wrapping_sub(count).wrapping_add(offset);
            *slot = f32::from_bits(
                self.shared.samples[index & self.shared.mask].load(Ordering::Relaxed),
            );
        }
        written
    }

    /// How many samples have been written in total.
    pub fn samples_written(&self) -> usize {
        self.shared.written.load(Ordering::Acquire)
    }

    #[inline]
    fn store(&self, index: usize, sample: f32) {
        self.shared.samples[index & self.shared.mask].store(sample.to_bits(), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_keeps_the_latest_samples_in_order() {
        let scope = Scope::new(8);
        for n in 0..20 {
            scope.write(n as f32);
        }
        let mut latest = [0.0; 4];
        assert_eq!(scope.read_latest(&mut latest), 20);
        assert_eq!(latest, [16.0, 17.0, 18.0, 19.0]);
        assert_eq!(scope.samples_written(), 20);
    }

    #[test]
    fn before_anything_is_written_it_reads_silence() {
        let scope = Scope::new(16);
        scope.write(1.0);
        let mut latest = [9.0; 4];
        scope.read_latest(&mut latest);
        assert_eq!(latest, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn asking_for_more_than_it_remembers_pads_with_silence() {
        let scope = Scope::new(4);
        assert_eq!(scope.capacity(), 4);
        for n in 1..=6 {
            scope.write(n as f32);
        }
        let mut latest = [9.0; 6];
        scope.read_latest(&mut latest);
        assert_eq!(latest, [0.0, 0.0, 3.0, 4.0, 5.0, 6.0]);
    }

    #[test]
    fn a_block_is_mixed_to_mono() {
        let scope = Scope::new(8);
        let (mut left, mut right) = ([1.0, 0.0, -1.0], [0.0, 0.5, -1.0]);
        let audio: [&mut [f32]; 2] = [&mut left, &mut right];
        scope.write_mono(&audio);
        let mut latest = [0.0; 3];
        assert_eq!(scope.read_latest(&mut latest), 3);
        assert_eq!(latest, [0.5, 0.25, -1.0]);

        scope.write_mono(&[]);
        assert_eq!(scope.samples_written(), 3, "no channels, nothing written");
    }

    #[test]
    fn clones_share_the_recording_across_threads() {
        let scope = Scope::new(1024);
        let writer = scope.clone();
        let thread = std::thread::spawn(move || {
            for n in 0..10_000 {
                writer.write(n as f32);
            }
        });
        // Reading while the other thread writes must never crash or hang.
        let mut latest = [0.0; 256];
        while scope.read_latest(&mut latest) < 10_000 {}
        assert!(thread.join().is_ok());
        scope.read_latest(&mut latest);
        assert_eq!(latest[255], 9_999.0);
        assert_eq!(latest[0], 9_744.0);
    }
}
