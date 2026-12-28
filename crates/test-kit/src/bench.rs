//! How much CPU does your DSP use?
//!
//! Audio people do not think in nanoseconds per call. The useful number is: *what share of one
//! CPU core does this plugin need to keep up with real time?* That is what this measures.
//!
//! Put this in `benches/process.rs` of a plugin (with `harness = false` in `Cargo.toml`):
//!
//! ```ignore
//! fn main() {
//!     test_kit::bench::effect("my-effect", MyDsp::default, &Settings::default());
//! }
//! ```
//!
//! and run it with `cargo xtask bench` (or `cargo bench -p my-effect`).

use dsp_kit::{AuxInput, Event, EventBuffer, ProcessContext, ProcessSpec, Processor, Transport};
use std::time::{Duration, Instant};

const SAMPLE_RATE: f32 = 48_000.0;
const NUM_CHANNELS: usize = 2;
const BLOCK_SIZES: [usize; 2] = [64, 512];
/// Each measurement processes this much audio...
const SECONDS_PER_PASS: usize = 2;
/// ...and is repeated for about this long. The fastest pass counts.
const MEASURE_FOR: Duration = Duration::from_millis(400);

/// The result of one measurement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Report {
    pub block_size: usize,
    /// Seconds of audio that were processed.
    pub audio_seconds: f64,
    /// Seconds it took to process them.
    pub wall_seconds: f64,
}

impl Report {
    /// How many times faster than real time. Below 1 the plugin cannot keep up at all.
    pub fn realtime_factor(&self) -> f64 {
        self.audio_seconds / self.wall_seconds.max(1.0e-12)
    }

    /// The share of one CPU core needed to run in real time, in percent.
    pub fn cpu_percent(&self) -> f64 {
        100.0 / self.realtime_factor()
    }
}

/// Measure an effect processing noise, and print the result.
pub fn effect<P: Processor>(
    name: &str,
    make: impl Fn() -> P,
    settings: &P::Settings,
) -> Vec<Report> {
    let num_frames = SAMPLE_RATE as usize * SECONDS_PER_PASS;
    let input: Vec<Vec<f32>> = (0..NUM_CHANNELS)
        .map(|channel| dsp_kit::signals::white_noise(channel as u32 + 1, 0.5, num_frames))
        .collect();
    run(name, make, settings, &input, &[])
}

/// Measure an instrument playing a sustained eight-note chord, and print the result.
pub fn instrument<P: Processor>(
    name: &str,
    make: impl Fn() -> P,
    settings: &P::Settings,
) -> Vec<Report> {
    let num_frames = SAMPLE_RATE as usize * SECONDS_PER_PASS;
    let input = crate::silence(NUM_CHANNELS, num_frames);
    let keys = [36, 48, 55, 60, 64, 67, 72, 76];
    let mut events: Vec<Event> = keys.iter().map(|key| Event::note_on(0, *key, 0.8)).collect();
    // Release everything shortly before the end so every pass starts from the same place.
    let release_at = (num_frames - num_frames / 8) as u32;
    events.extend(keys.iter().map(|key| Event::note_off(release_at, *key)));
    run(name, make, settings, &input, &events)
}

fn run<P: Processor>(
    name: &str,
    make: impl Fn() -> P,
    settings: &P::Settings,
    input: &[Vec<f32>],
    events: &[Event],
) -> Vec<Report> {
    if cfg!(debug_assertions) {
        println!(
            "{name}: this is a debug build, the numbers below mean nothing. Use `cargo bench`."
        );
    }
    BLOCK_SIZES
        .iter()
        .map(|block_size| {
            let mut processor = make();
            let report = measure(&mut processor, settings, input, events, *block_size);
            println!(
                "{name:<16} {:>3} kHz  {:>4} samples/block  {:>8.3}% of one core  ({:.0}x realtime)",
                SAMPLE_RATE / 1000.0,
                report.block_size,
                report.cpu_percent(),
                report.realtime_factor(),
            );
            report
        })
        .collect()
}

/// Measure how long `processor` takes to get through `input` in blocks of `block_size`.
///
/// `events` use offsets from the start of `input`.
pub fn measure<P: Processor>(
    processor: &mut P,
    settings: &P::Settings,
    input: &[Vec<f32>],
    events: &[Event],
    block_size: usize,
) -> Report {
    let block_size = block_size.max(1);
    // Only whole blocks, so the loop below never has to build a shorter one.
    let num_blocks = input.first().map_or(0, Vec::len) / block_size;
    processor.prepare(ProcessSpec::new(SAMPLE_RATE, block_size, input.len()));

    // Everything the loop needs is prepared up front, so only `process` is being timed
    // (plus one copy of the input per block, which a host has to do as well).
    let events_per_block: Vec<Vec<Event>> = (0..num_blocks)
        .map(|block_index| {
            let start = block_index * block_size;
            events
                .iter()
                .filter(|event| (start..start + block_size).contains(&(event.offset as usize)))
                .map(|event| Event { offset: event.offset - start as u32, ..*event })
                .collect()
        })
        .collect();
    let mut work = vec![vec![0.0_f32; block_size]; input.len()];
    let mut block: Vec<&mut [f32]> = work.iter_mut().map(Vec::as_mut_slice).collect();
    let mut events_out = EventBuffer::with_capacity(EventBuffer::DEFAULT_CAPACITY);
    let transport = Transport::playing_at(120.0);

    let mut fastest = Duration::MAX;
    let started = Instant::now();
    let mut passes = 0;
    while passes < 3 || started.elapsed() < MEASURE_FOR {
        processor.reset();
        let pass_started = Instant::now();
        for (block_index, block_events) in events_per_block.iter().enumerate() {
            let start = block_index * block_size;
            for (scratch, source) in block.iter_mut().zip(input) {
                scratch.copy_from_slice(&source[start..start + block_size]);
            }
            events_out.clear();
            let mut ctx = ProcessContext {
                transport: &transport,
                events: block_events,
                events_out: &mut events_out,
                sidechain: AuxInput::NONE,
            };
            processor.process(&mut block, &mut ctx, settings);
        }
        std::hint::black_box(&mut block);
        fastest = fastest.min(pass_started.elapsed());
        passes += 1;
    }

    Report {
        block_size,
        audio_seconds: (num_blocks * block_size) as f64 / f64::from(SAMPLE_RATE),
        wall_seconds: fastest.as_secs_f64(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_math() {
        let report = Report { block_size: 64, audio_seconds: 2.0, wall_seconds: 0.02 };
        assert!((report.realtime_factor() - 100.0).abs() < 1e-9);
        assert!((report.cpu_percent() - 1.0).abs() < 1e-9);
    }
}
