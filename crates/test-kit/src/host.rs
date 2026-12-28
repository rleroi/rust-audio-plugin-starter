//! A miniature host: feeds a processor block by block, like a DAW would.

use crate::no_alloc;
use dsp_kit::{AuxInput, Event, EventBuffer, ProcessContext, ProcessSpec, Processor, Transport};

/// The result of [`TestHost::render`].
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    /// The output audio: one `Vec` per channel.
    pub audio: Vec<Vec<f32>>,
    /// Every event the processor sent. Offsets count from the start of the render.
    pub events: Vec<Event>,
}

/// Plays the role of the host in tests.
///
/// ```
/// # use dsp_kit::{ProcessContext, ProcessSpec, Processor};
/// # #[derive(Default)] struct MyDsp;
/// # impl Processor for MyDsp {
/// #     type Settings = ();
/// #     fn prepare(&mut self, _: ProcessSpec) {}
/// #     fn reset(&mut self) {}
/// #     fn process(&mut self, _: &mut [&mut [f32]], _: &mut ProcessContext, _: &()) {}
/// # }
/// use dsp_kit::{Event, Transport};
/// use test_kit::TestHost;
///
/// let host = TestHost::new(48_000.0, 64)            // 48 kHz, blocks of 64 samples
///     .with_transport(Transport::playing_at(120.0))  // the song is playing at 120 BPM
///     .with_events(vec![Event::note_on(0, 60, 0.8), Event::note_off(24_000, 60)]);
///
/// let output = host.render(&mut MyDsp, &(), &test_kit::silence(2, 48_000));
/// assert_eq!(output.audio.len(), 2);
/// ```
#[derive(Debug, Clone)]
pub struct TestHost {
    sample_rate: f32,
    block_sizes: Vec<usize>,
    transport: Transport,
    events: Vec<Event>,
    sidechain: Vec<Vec<f32>>,
}

enum SettingsSource<'a, S> {
    Fixed(&'a S),
    PerBlock(&'a mut dyn FnMut(usize) -> S),
}

impl TestHost {
    /// A host running at `sample_rate` that hands out blocks of `block_size` samples.
    pub fn new(sample_rate: f32, block_size: usize) -> Self {
        assert!(block_size > 0, "block size must be at least 1");
        Self {
            sample_rate,
            block_sizes: vec![block_size],
            transport: Transport::stopped(),
            events: Vec::new(),
            sidechain: Vec::new(),
        }
    }

    /// Hand out blocks of varying sizes, cycling through `block_sizes`. Real hosts do this too.
    /// A size of zero is allowed (hosts occasionally send empty blocks).
    #[must_use]
    pub fn with_block_sizes(mut self, block_sizes: &[usize]) -> Self {
        assert!(block_sizes.iter().any(|size| *size > 0), "need at least one non-empty block");
        self.block_sizes = block_sizes.to_vec();
        self
    }

    /// The state of the timeline at the start of the render. It advances while rendering.
    #[must_use]
    pub fn with_transport(mut self, transport: Transport) -> Self {
        self.transport = transport;
        self
    }

    /// Notes and other events to send. Offsets count from the start of the render.
    #[must_use]
    pub fn with_events(mut self, mut events: Vec<Event>) -> Self {
        events.sort_by_key(|event| event.offset);
        self.events = events;
        self
    }

    /// Audio for the sidechain input: one `Vec` per channel, as long as the main input.
    #[must_use]
    pub fn with_sidechain(mut self, sidechain: Vec<Vec<f32>>) -> Self {
        self.sidechain = sidechain;
        self
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// The [`ProcessSpec`] this host prepares processors with.
    pub fn spec(&self, num_channels: usize) -> ProcessSpec {
        let max_block_size = self.block_sizes.iter().copied().max().unwrap_or(1).max(1);
        ProcessSpec::new(self.sample_rate, max_block_size, num_channels)
    }

    /// Prepare the processor and run `input` through it with the same settings throughout.
    ///
    /// `input` has one `Vec` per channel, all of the same length. For instruments, pass
    /// [`silence`](crate::silence).
    pub fn render<P: Processor>(
        &self,
        processor: &mut P,
        settings: &P::Settings,
        input: &[Vec<f32>],
    ) -> Rendered {
        processor.prepare(self.spec(input.len()));
        self.run(processor, SettingsSource::Fixed(settings), input, false).0
    }

    /// Like [`render`](Self::render), with settings that change over time: `settings_at` is
    /// called before every block with the position of that block in samples. This is what
    /// automation looks like to your DSP.
    pub fn render_automated<P: Processor>(
        &self,
        processor: &mut P,
        mut settings_at: impl FnMut(usize) -> P::Settings,
        input: &[Vec<f32>],
    ) -> Rendered {
        processor.prepare(self.spec(input.len()));
        self.run(processor, SettingsSource::PerBlock(&mut settings_at), input, false).0
    }

    /// Like [`render`](Self::render), but without calling `prepare` first: the processor
    /// continues from whatever state it is in.
    pub fn render_more<P: Processor>(
        &self,
        processor: &mut P,
        settings: &P::Settings,
        input: &[Vec<f32>],
    ) -> Rendered {
        self.run(processor, SettingsSource::Fixed(settings), input, false).0
    }

    /// Like [`render_more`](Self::render_more), and also counts how often `process` touched the
    /// memory allocator. The count is `None` when counting is impossible (release builds).
    pub fn render_counting_allocations<P: Processor>(
        &self,
        processor: &mut P,
        settings: &P::Settings,
        input: &[Vec<f32>],
    ) -> (Rendered, Option<u32>) {
        self.run(processor, SettingsSource::Fixed(settings), input, true)
    }

    fn run<P: Processor>(
        &self,
        processor: &mut P,
        mut settings: SettingsSource<'_, P::Settings>,
        input: &[Vec<f32>],
        count_allocations: bool,
    ) -> (Rendered, Option<u32>) {
        let num_frames = input.first().map_or(0, Vec::len);
        assert!(
            input.iter().all(|channel| channel.len() == num_frames),
            "all input channels must have the same length"
        );
        assert!(
            self.sidechain.iter().all(|channel| channel.len() >= num_frames),
            "the sidechain must be at least as long as the input"
        );

        let mut audio = input.to_vec();
        let mut sidechain = self.sidechain.clone();
        let mut events_out = EventBuffer::with_capacity(EventBuffer::DEFAULT_CAPACITY);
        let mut sent_events = Vec::new();
        let mut transport = self.transport;
        let mut allocations = count_allocations.then_some(0_u32);
        if count_allocations && no_alloc::checker() != no_alloc::Checker::Active {
            allocations = None;
        }

        let mut position = 0;
        let mut block_index = 0;
        while position < num_frames {
            let block_size = self.block_sizes[block_index % self.block_sizes.len()];
            let end = (position + block_size).min(num_frames);
            block_index += 1;

            let block_events: Vec<Event> = self
                .events
                .iter()
                .filter(|event| (position..end).contains(&(event.offset as usize)))
                .map(|event| Event { offset: event.offset - position as u32, ..*event })
                .collect();
            let mut block: Vec<&mut [f32]> =
                audio.iter_mut().map(|channel| &mut channel[position..end]).collect();
            let sidechain_block: Vec<&mut [f32]> =
                sidechain.iter_mut().map(|channel| &mut channel[position..end]).collect();

            let owned_settings;
            let block_settings = match &mut settings {
                SettingsSource::Fixed(settings) => *settings,
                SettingsSource::PerBlock(settings_at) => {
                    owned_settings = settings_at(position);
                    &owned_settings
                }
            };

            events_out.clear();
            let mut ctx = ProcessContext {
                transport: &transport,
                events: &block_events,
                events_out: &mut events_out,
                sidechain: AuxInput::new(&sidechain_block),
            };

            match &mut allocations {
                // Stop counting after the first offending block: one is enough to fail a test,
                // and it keeps the log readable.
                Some(count) if *count == 0 => {
                    let ((), counted) = no_alloc::count_allocations(|| {
                        processor.process(&mut block, &mut ctx, block_settings);
                    });
                    *count += counted.unwrap_or(0);
                }
                _ => processor.process(&mut block, &mut ctx, block_settings),
            }

            sent_events.extend(
                events_out
                    .iter()
                    .map(|event| Event { offset: event.offset + position as u32, ..*event }),
            );
            transport = transport.advanced_by(end - position, self.sample_rate);
            position = end;
        }

        (Rendered { audio, events: sent_events }, allocations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsp_kit::EventKind;

    /// Writes the block-relative frame index into the audio and echoes every event back.
    #[derive(Default)]
    struct Probe {
        prepared_with: Option<ProcessSpec>,
        block_lengths: Vec<usize>,
        tempos: Vec<Option<f64>>,
        positions: Vec<Option<i64>>,
        sidechain_sum: f32,
    }

    impl Processor for Probe {
        type Settings = f32;

        fn prepare(&mut self, spec: ProcessSpec) {
            self.prepared_with = Some(spec);
        }

        fn reset(&mut self) {}

        fn process(&mut self, audio: &mut [&mut [f32]], ctx: &mut ProcessContext<'_>, add: &f32) {
            let frames = dsp_kit::num_frames(audio);
            self.block_lengths.push(frames);
            self.tempos.push(ctx.transport.tempo_bpm);
            self.positions.push(ctx.transport.position_samples);
            for channel in audio.iter_mut() {
                for (frame, sample) in channel.iter_mut().enumerate() {
                    *sample += frame as f32 + add;
                }
            }
            for event in ctx.events {
                ctx.events_out.push(*event);
            }
            if let Some(sidechain) = ctx.sidechain.channel(0) {
                self.sidechain_sum += sidechain.iter().sum::<f32>();
            }
        }
    }

    #[test]
    fn splits_the_input_into_blocks_and_prepares_first() {
        let mut probe = Probe::default();
        let output = TestHost::new(44_100.0, 4).render(&mut probe, &0.0, &crate::silence(2, 10));

        assert_eq!(probe.prepared_with, Some(ProcessSpec::new(44_100.0, 4, 2)));
        assert_eq!(probe.block_lengths, [4, 4, 2]);
        assert_eq!(output.audio[0], [0.0, 1.0, 2.0, 3.0, 0.0, 1.0, 2.0, 3.0, 0.0, 1.0]);
        assert_eq!(output.audio[1], output.audio[0]);
    }

    #[test]
    fn cycles_through_varying_block_sizes_including_empty_ones() {
        let mut probe = Probe::default();
        let host = TestHost::new(48_000.0, 1).with_block_sizes(&[3, 0, 5]);
        host.render(&mut probe, &0.0, &crate::silence(1, 12));
        assert_eq!(probe.block_lengths, [3, 0, 5, 3, 0, 1]);
        assert_eq!(probe.prepared_with.map(|spec| spec.max_block_size), Some(5));
    }

    #[test]
    fn events_arrive_in_the_right_block_with_block_relative_offsets() {
        let mut probe = Probe::default();
        let host = TestHost::new(48_000.0, 4)
            .with_events(vec![Event::note_off(9, 60), Event::note_on(5, 60, 1.0)]);
        let output = host.render(&mut probe, &0.0, &crate::silence(1, 12));

        // The probe echoes events with the offset it saw; the host converts back to absolute.
        assert_eq!(output.events, [Event::note_on(5, 60, 1.0), Event::note_off(9, 60)]);
        assert!(matches!(output.events[0].kind, EventKind::NoteOn { .. }));
    }

    #[test]
    fn transport_advances_between_blocks() {
        let mut probe = Probe::default();
        let host = TestHost::new(48_000.0, 100).with_transport(Transport::playing_at(90.0));
        host.render(&mut probe, &0.0, &crate::silence(1, 250));
        assert_eq!(probe.tempos, [Some(90.0); 3]);
        assert_eq!(probe.positions, [Some(0), Some(100), Some(200)]);
    }

    #[test]
    fn automated_settings_are_asked_for_every_block() {
        let mut probe = Probe::default();
        let host = TestHost::new(48_000.0, 2);
        let output =
            host.render_automated(&mut probe, |position| position as f32, &crate::silence(1, 6));
        assert_eq!(output.audio[0], [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    }

    #[test]
    fn sidechain_is_delivered_block_by_block() {
        let mut probe = Probe::default();
        let host = TestHost::new(48_000.0, 4).with_sidechain(vec![vec![1.0; 10]]);
        host.render(&mut probe, &0.0, &crate::silence(1, 10));
        assert_eq!(probe.sidechain_sum, 10.0);
    }

    #[test]
    fn render_more_continues_without_preparing_again() {
        let mut probe = Probe::default();
        let host = TestHost::new(48_000.0, 4);
        host.render_more(&mut probe, &0.0, &crate::silence(1, 4));
        assert_eq!(probe.prepared_with, None);
    }
}
