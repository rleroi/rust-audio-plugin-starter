//! Which keys are down: shared between the editor and the audio thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The 128 keys of a keyboard, each down or up, shared between threads without locks.
///
/// Two uses, each with its own `HeldKeys`:
///
/// - **An on-screen keyboard that plays.** The editor marks keys as down and up; the DSP asks
///   once per block what [`changed`](Self::changes) and plays those notes.
/// - **Showing what is sounding.** The DSP marks keys, the editor reads them to light up its
///   keyboard.
///
/// ```
/// use dsp_kit::keys::{HeldKeys, KeyStates};
///
/// let keys = HeldKeys::new();
/// let for_editor = keys.clone(); // a handle to the same keys
/// let mut known = KeyStates::default(); // the audio thread's memory of last time
///
/// for_editor.set(60, true);
/// let mut played = Vec::new();
/// keys.changes(&mut known, |key, down| played.push((key, down)));
/// assert_eq!(played, [(60, true)]);
/// ```
#[derive(Debug, Clone, Default)]
pub struct HeldKeys {
    bits: Arc<[AtomicU64; 2]>,
}

/// A snapshot of all keys, to compare a later one with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyStates([u64; 2]);

impl HeldKeys {
    /// Allocates once: create it when the plugin is created.
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark a key as down or up. Keys above 127 do not exist and are ignored.
    pub fn set(&self, key: u8, down: bool) {
        let Some(word) = self.bits.get(usize::from(key / 64)) else { return };
        let bit = 1_u64 << (key % 64);
        if down {
            word.fetch_or(bit, Ordering::Relaxed);
        } else {
            word.fetch_and(!bit, Ordering::Relaxed);
        }
    }

    pub fn is_down(&self, key: u8) -> bool {
        self.bits
            .get(usize::from(key / 64))
            .is_some_and(|word| word.load(Ordering::Relaxed) & (1_u64 << (key % 64)) != 0)
    }

    /// Mark every key as up.
    pub fn clear(&self) {
        for word in self.bits.iter() {
            word.store(0, Ordering::Relaxed);
        }
    }

    /// Call `changed(key, is_down)` for every key that is not as `known` remembers it, and
    /// bring `known` up to date. Does not allocate or wait.
    pub fn changes(&self, known: &mut KeyStates, mut changed: impl FnMut(u8, bool)) {
        for (index, (word, known)) in self.bits.iter().zip(&mut known.0).enumerate() {
            let now = word.load(Ordering::Relaxed);
            let mut different = now ^ *known;
            while different != 0 {
                let bit = different.trailing_zeros();
                different &= different - 1;
                changed((index as u32 * 64 + bit) as u8, now & (1_u64 << bit) != 0);
            }
            *known = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_down_and_up_across_handles() {
        let keys = HeldKeys::new();
        let other = keys.clone();
        keys.set(0, true);
        keys.set(64, true);
        keys.set(127, true);
        assert!(other.is_down(0) && other.is_down(64) && other.is_down(127));
        assert!(!other.is_down(1) && !other.is_down(63) && !other.is_down(200));
        other.set(64, false);
        assert!(!keys.is_down(64));
        keys.set(200, true); // no such key
        keys.clear();
        assert!(!keys.is_down(0) && !keys.is_down(127));
    }

    #[test]
    fn only_changes_are_reported_and_only_once() {
        let keys = HeldKeys::new();
        let mut known = KeyStates::default();
        let mut seen = Vec::new();
        keys.set(60, true);
        keys.set(100, true);
        keys.changes(&mut known, |key, down| seen.push((key, down)));
        assert_eq!(seen, [(60, true), (100, true)]);

        seen.clear();
        keys.changes(&mut known, |key, down| seen.push((key, down)));
        assert!(seen.is_empty());

        keys.set(60, false);
        keys.changes(&mut known, |key, down| seen.push((key, down)));
        assert_eq!(seen, [(60, false)]);
    }
}
