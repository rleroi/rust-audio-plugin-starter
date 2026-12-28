//! Handing something big to the audio thread: a sample, a wavetable, an impulse response.
//!
//! The audio thread may not wait and may not free memory. So a new sample cannot simply be
//! put in place while the old one is thrown away: both steps could stall the audio. A
//! handoff does it in the right order:
//!
//! 1. Some other thread loads the new value and [sends](Sender::send) it. That never waits
//!    for the audio thread.
//! 2. The audio thread [picks it up](Receiver::update) at the start of a block: a few
//!    instructions, no lock, no memory management.
//! 3. The old value travels back and is freed by the sending side, the next time it sends
//!    or [tidies up](Sender::tidy).
//!
//! ```
//! use dsp_kit::handoff::handoff;
//!
//! let (sender, mut receiver) = handoff::<Vec<f32>>();
//!
//! // Somewhere off the audio thread: load, decode, allocate at leisure.
//! sender.send(vec![0.0; 48_000]);
//!
//! // On the audio thread, once per block:
//! if receiver.update() {
//!     // A new value arrived: restart whatever was reading the old one.
//! }
//! if let Some(sample) = receiver.get() {
//!     assert_eq!(sample.len(), 48_000);
//! }
//! ```

use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{Arc, Mutex};

/// How many values can be on their way at once. Sending faster than the audio thread picks
/// up (many times within one block) drops the surplus.
const CAPACITY: usize = 8;

/// Make a connected [`Sender`] and [`Receiver`]. Allocates: call it when the plugin is
/// created.
pub fn handoff<T: Send>() -> (Sender<T>, Receiver<T>) {
    let (forward_in, forward_out) = RingBuffer::new(CAPACITY);
    // One more than can arrive, so there is always room for the old value to go back.
    let (back_in, back_out) = RingBuffer::new(CAPACITY + 1);
    let ends = Ends { forward: forward_in, back: back_out };
    (
        Sender { ends: Arc::new(Mutex::new(ends)) },
        Receiver { forward: forward_out, back: back_in, current: None },
    )
}

/// The side that makes new values. Lives anywhere but on the audio thread. Clone it to
/// send from several places.
#[derive(Debug)]
pub struct Sender<T> {
    // A lock, but only between the senders: the audio thread never touches it.
    ends: Arc<Mutex<Ends<T>>>,
}

struct Ends<T> {
    forward: Producer<T>,
    back: Consumer<T>,
}

impl<T> std::fmt::Debug for Ends<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Ends")
    }
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self { ends: self.ends.clone() }
    }
}

impl<T> Sender<T> {
    /// Hand `value` to the audio thread, which will use it from its next block on. Also
    /// frees the values that came back since the last time.
    ///
    /// Returns `false`, and frees `value`, if too many values are already on their way.
    pub fn send(&self, value: T) -> bool {
        let Ok(mut ends) = self.ends.lock() else { return false };
        while ends.back.pop().is_ok() {}
        ends.forward.push(value).is_ok()
    }

    /// Free the values that came back from the audio thread. Call it now and then (for
    /// example when drawing the editor) if what you hand over is big and seldom replaced.
    pub fn tidy(&self) {
        if let Ok(mut ends) = self.ends.lock() {
            while ends.back.pop().is_ok() {}
        }
    }
}

/// The side that uses the values: the audio thread.
#[derive(Debug)]
pub struct Receiver<T> {
    forward: Consumer<T>,
    back: Producer<T>,
    current: Option<T>,
}

impl<T> Receiver<T> {
    /// Switch to the newest value, if one was sent. Returns whether something changed.
    ///
    /// Call it at the start of every block. It does not wait, allocate or free.
    pub fn update(&mut self) -> bool {
        let mut changed = false;
        while let Ok(newer) = self.forward.pop() {
            if let Some(older) = self.current.replace(newer) {
                // Back to the sender, to be freed there. (If the way back is ever full, the
                // value is freed here after all: it cannot be, see `handoff`.)
                let _ = self.back.push(older);
            }
            changed = true;
        }
        changed
    }

    /// The value in use: the last one [`update`](Self::update) switched to.
    pub fn get(&self) -> Option<&T> {
        self.current.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Counts how often it is dropped.
    struct Tracked {
        value: u32,
        drops: Arc<AtomicUsize>,
    }

    impl Drop for Tracked {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn nothing_arrives_until_something_is_sent() {
        let (sender, mut receiver) = handoff::<u32>();
        assert!(!receiver.update());
        assert_eq!(receiver.get(), None);
        assert!(sender.send(7));
        assert_eq!(receiver.get(), None, "only `update` switches");
        assert!(receiver.update());
        assert_eq!(receiver.get(), Some(&7));
        assert!(!receiver.update());
        assert_eq!(receiver.get(), Some(&7));
    }

    #[test]
    fn the_newest_value_wins_and_old_ones_are_freed_by_the_sender() {
        let drops = Arc::new(AtomicUsize::new(0));
        let tracked = |value| Tracked { value, drops: drops.clone() };
        let (sender, mut receiver) = handoff();

        assert!(sender.send(tracked(1)));
        assert!(sender.send(tracked(2)));
        assert!(receiver.update());
        assert_eq!(receiver.get().map(|tracked| tracked.value), Some(2));
        // The receiving side has let go of 1, but has not freed it.
        assert_eq!(drops.load(Ordering::Relaxed), 0);

        // The next send frees it, on the sending side.
        assert!(sender.send(tracked(3)));
        assert_eq!(drops.load(Ordering::Relaxed), 1);
        assert!(receiver.update());
        assert_eq!(drops.load(Ordering::Relaxed), 1);

        sender.clone().tidy();
        assert_eq!(drops.load(Ordering::Relaxed), 2);
        assert_eq!(receiver.get().map(|tracked| tracked.value), Some(3));
    }

    #[test]
    fn sending_far_too_fast_drops_the_surplus_and_nothing_breaks() {
        let (sender, mut receiver) = handoff::<u32>();
        let accepted = (0..100).filter(|value| sender.send(*value)).count();
        assert_eq!(accepted, CAPACITY);
        assert!(receiver.update());
        assert_eq!(receiver.get(), Some(&(CAPACITY as u32 - 1)));
        // Room again.
        assert!(sender.send(500));
        assert!(receiver.update());
        assert_eq!(receiver.get(), Some(&500));
    }

    #[test]
    fn works_across_threads() {
        let (sender, mut receiver) = handoff::<Vec<u32>>();
        let loader = std::thread::spawn(move || {
            for round in 0..50 {
                while !sender.send(vec![round; 100]) {
                    std::thread::yield_now();
                }
            }
        });
        let mut latest = None;
        while latest != Some(49) {
            receiver.update();
            latest = receiver.get().map(|values| values[0]);
            std::thread::yield_now();
        }
        assert!(loader.join().is_ok());
    }
}
