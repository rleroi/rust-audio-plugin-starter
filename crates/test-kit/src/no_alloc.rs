//! Catch memory allocations on the audio thread.
//!
//! Allocating memory can take an unpredictable amount of time, which is why audio code must not
//! do it. This module counts how often a piece of code asks the allocator for something.
//!
//! It works by swapping in a special global allocator. Plugin crates get that allocator for
//! free in debug builds (through the framework's `assert_process_allocs` feature). Tests of a
//! crate that does *not* depend on the framework have to install it themselves, with one line
//! at the top of the test file:
//!
//! ```ignore
//! test_kit::install_alloc_checker!();
//! ```
//!
//! Counting only works in debug builds; `cargo test --release` skips these checks.

use std::sync::OnceLock;

#[cfg(debug_assertions)]
pub use nice_assert_no_alloc::AllocDisabler;

/// Install the allocation-counting allocator in this test binary.
///
/// Only needed in tests of crates that do not depend on the plugin framework. Using it in a
/// plugin's tests gives a "conflicts with global allocator" compile error - just remove it there.
#[macro_export]
macro_rules! install_alloc_checker {
    () => {
        #[cfg(debug_assertions)]
        #[global_allocator]
        static ALLOC_CHECKER: $crate::no_alloc::AllocDisabler = $crate::no_alloc::AllocDisabler;
    };
}

/// Run `f` and count how often it allocated or freed memory.
///
/// Returns `None` for the count when counting is impossible in this build (release builds).
#[cfg(debug_assertions)]
pub fn count_allocations<T>(f: impl FnOnce() -> T) -> (T, Option<u32>) {
    let before = nice_assert_no_alloc::violation_count();
    let result = nice_assert_no_alloc::assert_no_alloc(f);
    let after = nice_assert_no_alloc::violation_count();
    (result, Some(after.saturating_sub(before)))
}

/// Run `f` and count how often it allocated or freed memory.
///
/// Returns `None` for the count when counting is impossible in this build (release builds).
#[cfg(not(debug_assertions))]
pub fn count_allocations<T>(f: impl FnOnce() -> T) -> (T, Option<u32>) {
    (f(), None)
}

/// What allocation counting can do in this test binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checker {
    /// Allocations are being counted.
    Active,
    /// Debug build, but the counting allocator is not installed in this test binary.
    NotInstalled,
    /// Release build: counting is compiled out.
    Unavailable,
}

/// Find out whether allocations can be counted here, by allocating on purpose and looking at
/// the counter.
pub fn checker() -> Checker {
    static CHECKER: OnceLock<Checker> = OnceLock::new();
    *CHECKER.get_or_init(|| {
        // The counter prints a warning for every allocation it catches, also for this one.
        // Say so, or the warning looks like a problem in the code under test.
        #[cfg(debug_assertions)]
        eprintln!("test-kit: allocating once on purpose, to see that it gets counted...");
        let (_, count) = count_allocations(|| {
            let probe = std::hint::black_box(Vec::<u8>::with_capacity(64));
            drop(probe);
        });
        match count {
            None => Checker::Unavailable,
            Some(0) => Checker::NotInstalled,
            Some(_) => Checker::Active,
        }
    })
}

/// Panic if `f` allocates or frees memory.
///
/// In release builds, and when the counting allocator is not installed, this only runs `f`.
pub fn assert_no_alloc<T>(f: impl FnOnce() -> T) -> T {
    let (result, count) = count_allocations(f);
    if let Some(count) = count.filter(|count| *count > 0) {
        panic!(
            "this code touched the memory allocator {count} time(s). Audio code must not \
             allocate: move the allocation to `prepare`."
        );
    }
    result
}
