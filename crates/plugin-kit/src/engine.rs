//! Runs a [`Processor`] inside a plugin.

use crate::bridge;
use crate::level::OutputLevel;
use dsp_kit::signals::DrumLoop;
use dsp_kit::{
    AuxInput, Event, EventBuffer, ProcessContext, ProcessSpec, Processor, SoftBypass, Transport,
    num_frames,
};
use nice_plug::prelude::{
    ActivateContext, AudioIOLayout, AuxiliaryBuffers, Buffer, BufferConfig, NonZeroU32, Plugin,
    PluginApi, ProcessContext as HostContext, ProcessStatus,
};

/// How many incoming events fit in one block. More than that are dropped: the audio thread
/// must not allocate.
const EVENT_CAPACITY: usize = 1024;

/// If a host sends a longer block than it promised, the block is cut into pieces. This is the
/// largest number of channels that can be cut up that way.
const MAX_SPLIT_CHANNELS: usize = 64;

/// Set this environment variable (to anything but `0`) and the standalone app feeds a drum
/// loop into effects, so there is something to listen to. `cargo xtask dev` does that for you.
pub const DEV_SIGNAL_VARIABLE: &str = "PLUGIN_DEV_SIGNAL";

/// The part of a plugin that runs your DSP: it sits between the host and a
/// [`Processor`], and does the chores every plugin needs.
///
/// - Tells the processor the sample rate and block size, and reports its latency to the host.
/// - Translates the host's clock, notes and sidechain into plain `dsp-kit` types, and the
///   processor's outgoing notes back.
/// - Adds a click-free bypass that stays in time ([`process_with_bypass`]).
/// - Measures the output level for a meter ([`output_level`]).
/// - Protects the processor from blocks longer than the host promised.
///
/// A plugin keeps one in its struct and forwards three calls to it:
///
/// ```ignore
/// fn activate(&mut self, layout: &AudioIOLayout, config: &BufferConfig,
///             context: &mut impl ActivateContext<Self>) -> bool {
///     self.engine.activate(layout, config, context)
/// }
///
/// fn reset(&mut self) {
///     self.engine.reset();
/// }
///
/// fn process(&mut self, buffer: &mut Buffer, aux: &mut AuxiliaryBuffers,
///            context: &mut impl ProcessContext<Self>) -> ProcessStatus {
///     let settings = self.params.settings();
///     let bypassed = self.params.bypass.value();
///     self.engine.process_with_bypass(buffer, aux, context, &settings, bypassed)
/// }
/// ```
///
/// [`process_with_bypass`]: Self::process_with_bypass
/// [`output_level`]: Self::output_level
#[derive(Debug)]
pub struct Engine<P: Processor> {
    core: Core<P>,
    /// The events of the current block, translated. Never grows after `new`.
    events_in: Vec<Event>,
    /// The latency the host was last told about.
    reported_latency: Option<u32>,
}

impl<P: Processor> Engine<P> {
    /// Wrap `processor`. Allocates, so do this when the plugin is created.
    pub fn new(processor: P) -> Self {
        Self {
            core: Core::new(processor),
            events_in: Vec::with_capacity(EVENT_CAPACITY),
            reported_latency: None,
        }
    }

    /// The wrapped processor.
    pub fn processor(&self) -> &P {
        self.core.processor.inner()
    }

    /// The wrapped processor, mutably.
    pub fn processor_mut(&mut self) -> &mut P {
        self.core.processor.inner_mut()
    }

    /// A handle to the plugin's output level, for a meter in the editor.
    pub fn output_level(&self) -> OutputLevel {
        self.core.level.clone()
    }

    /// Call from [`Plugin::activate`]: the sample rate and block size are known now.
    pub fn activate<Plug: Plugin>(
        &mut self,
        layout: &AudioIOLayout,
        config: &BufferConfig,
        context: &mut impl ActivateContext<Plug>,
    ) -> bool {
        let channels = layout.main_output_channels.or(layout.main_input_channels);
        let spec = ProcessSpec::new(
            config.sample_rate,
            config.max_buffer_size as usize,
            channels.map_or(0, NonZeroU32::get) as usize,
        );
        let is_effect = layout.main_input_channels.is_some();
        let dev_signal =
            is_effect && context.plugin_api() == PluginApi::Standalone && dev_signal_requested();
        self.core.prepare(spec, dev_signal);

        let latency = self.core.processor.latency_samples();
        context.set_latency_samples(latency);
        self.reported_latency = Some(latency);
        true
    }

    /// Call from [`Plugin::reset`]: playback restarts, forget the past.
    pub fn reset(&mut self) {
        self.core.reset();
    }

    /// Call from [`Plugin::process`], for plugins without a bypass switch (instruments, MIDI
    /// effects).
    pub fn process<Plug: Plugin>(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl HostContext<Plug>,
        settings: &P::Settings,
    ) -> ProcessStatus {
        self.run(buffer, aux, context, settings, None)
    }

    /// Call from [`Plugin::process`], for effects. While `bypassed` is set the audio passes
    /// through untouched; switching fades over a few milliseconds, and the dry signal is
    /// delayed by the processor's latency so nothing shifts in time
    /// (see [`dsp_kit::SoftBypass`]).
    pub fn process_with_bypass<Plug: Plugin>(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl HostContext<Plug>,
        settings: &P::Settings,
        bypassed: bool,
    ) -> ProcessStatus {
        self.run(buffer, aux, context, settings, Some(bypassed))
    }

    fn run<Plug: Plugin>(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl HostContext<Plug>,
        settings: &P::Settings,
        bypassed: Option<bool>,
    ) -> ProcessStatus {
        // What the host has to say.
        let events = &mut self.events_in;
        events.clear();
        while let Some(event) = context.next_event() {
            bridge::incoming(&event, |event| {
                if events.len() < events.capacity() {
                    events.push(event);
                }
            });
        }
        let transport = bridge::transport(context.transport());
        let sidechain = aux.inputs.first_mut().map(|sidechain| sidechain.as_slice());

        // The actual work.
        self.core.process(
            buffer.as_slice(),
            sidechain,
            transport,
            events,
            settings,
            bypassed,
            &mut |event| {
                // A full or missing output queue is the host's business: never panic over it.
                bridge::outgoing(&event, |event| drop(context.try_send_event(event)));
            },
        );

        // What the host needs to know.
        //
        // The latency was reported in `activate`, and a well-behaved processor never
        // changes it (see `Processor::latency_samples`). If it does change, the host is
        // told. That works, but not everywhere equally well: the framework asks a CLAP host
        // for a restart, and `clap-validator` flags plugins whose latency changes shortly
        // before they are deactivated.
        let latency = self.core.processor.latency_samples();
        if self.reported_latency != Some(latency) {
            context.set_latency_samples(latency);
            self.reported_latency = Some(latency);
        }
        bridge::status(match bypassed {
            Some(_) => self.core.processor.tail(),
            None => self.core.processor.inner().tail(),
        })
    }
}

fn dev_signal_requested() -> bool {
    std::env::var_os(DEV_SIGNAL_VARIABLE).is_some_and(|value| !value.is_empty() && value != "0")
}

/// The engine without the framework's types: everything that can be tested without a host.
#[derive(Debug)]
struct Core<P: Processor> {
    processor: SoftBypass<P>,
    spec: ProcessSpec,
    events_out: EventBuffer,
    level: OutputLevel,
    dev_signal: Option<DrumLoop>,
}

impl<P: Processor> Core<P> {
    fn new(processor: P) -> Self {
        Self {
            processor: SoftBypass::new(processor),
            spec: ProcessSpec::default(),
            events_out: EventBuffer::with_capacity(EventBuffer::DEFAULT_CAPACITY),
            level: OutputLevel::new(),
            dev_signal: None,
        }
    }

    /// Not on the audio thread: allocates.
    fn prepare(&mut self, spec: ProcessSpec, dev_signal: bool) {
        self.spec = spec;
        self.processor.prepare(spec);
        self.events_out.clear();
        self.level.set_channels(spec.num_channels);
        self.dev_signal = dev_signal.then(|| {
            let mut drums = DrumLoop::new();
            drums.prepare(spec.sample_rate, Transport::DEFAULT_TEMPO_BPM as f32);
            drums
        });
    }

    fn reset(&mut self) {
        self.processor.reset();
        self.events_out.clear();
    }

    /// Process one block from the host.
    ///
    /// `events` must be sorted by offset; their offsets are changed while processing.
    /// `bypassed` is `None` for plugins without a bypass. Outgoing events are passed to
    /// `send`, with offsets relative to the start of the block.
    #[allow(clippy::too_many_arguments)] // the host hands us this many things
    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        mut sidechain: Option<&mut [&mut [f32]]>,
        mut transport: Transport,
        events: &mut [Event],
        settings: &P::Settings,
        bypassed: Option<bool>,
        send: &mut dyn FnMut(Event),
    ) {
        let frames = num_frames(audio);
        if frames == 0 {
            return;
        }
        if let Some(drums) = &mut self.dev_signal {
            drums.fill(audio);
        }

        let longest = self.spec.max_block_size.max(1);
        if frames <= longest {
            // The normal case: the block is what the host promised.
            let sidechain = sidechain.as_deref().unwrap_or(&[]);
            self.process_piece(audio, sidechain, &transport, events, settings, bypassed);
            self.send_events(0, send);
        } else if audio.len() <= MAX_SPLIT_CHANNELS
            && sidechain.as_ref().is_none_or(|sidechain| sidechain.len() <= MAX_SPLIT_CHANNELS)
        {
            // The host sent more than it said it ever would (some do, when rendering offline or
            // with variable buffer sizes). The processor sized its buffers for `longest`, so
            // feed it the block in pieces of at most that length.
            let channels = audio.len();
            let mut start = 0;
            let mut next_event = 0;
            while start < frames {
                let end = (start + longest).min(frames);
                let length = end - start;

                let mut main: [&mut [f32]; MAX_SPLIT_CHANNELS] = std::array::from_fn(|_| empty());
                for (piece, channel) in main.iter_mut().zip(audio.iter_mut()) {
                    *piece = channel.get_mut(start..end).unwrap_or_default();
                }
                let mut side: [&mut [f32]; MAX_SPLIT_CHANNELS] = std::array::from_fn(|_| empty());
                let mut side_channels = 0;
                if let Some(sidechain) = sidechain.as_deref_mut() {
                    side_channels = sidechain.len();
                    for (piece, channel) in side.iter_mut().zip(sidechain.iter_mut()) {
                        *piece = channel.get_mut(start..end).unwrap_or_default();
                    }
                }

                // The events that fall into this piece, timed from its start. Whatever is left
                // at the end goes into the last piece.
                let pending = &mut events[next_event..];
                let count = if end == frames {
                    pending.len()
                } else {
                    pending.iter().take_while(|event| (event.offset as usize) < end).count()
                };
                for event in &mut pending[..count] {
                    let offset = (event.offset as usize).saturating_sub(start).min(length - 1);
                    event.offset = offset as u32;
                }
                next_event += count;

                self.process_piece(
                    &mut main[..channels],
                    &side[..side_channels],
                    &transport,
                    &pending[..count],
                    settings,
                    bypassed,
                );
                self.send_events(start, send);
                transport = transport.advanced_by(length, self.spec.sample_rate);
                start = end;
            }
        }
        // (A too-long block with more channels than we can cut up is left as it came in.)

        self.level.report(audio);
    }

    fn process_piece(
        &mut self,
        audio: &mut [&mut [f32]],
        sidechain: &[&mut [f32]],
        transport: &Transport,
        events: &[Event],
        settings: &P::Settings,
        bypassed: Option<bool>,
    ) {
        let mut context = ProcessContext::new(transport, &mut self.events_out)
            .with_events(events)
            .with_sidechain(AuxInput::new(sidechain));
        match bypassed {
            Some(bypassed) => self.processor.process(audio, &mut context, settings, bypassed),
            None => self.processor.inner_mut().process(audio, &mut context, settings),
        }
    }

    /// Hand the processor's outgoing events to the host. `start` is where in the host's block
    /// the piece they belong to began.
    fn send_events(&mut self, start: usize, send: &mut dyn FnMut(Event)) {
        for event in &self.events_out {
            send(Event::new(event.offset + start as u32, event.kind));
        }
        self.events_out.clear();
    }
}

/// A slice without samples, to fill unused channel slots with.
fn empty<'a>() -> &'a mut [f32] {
    &mut []
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsp_kit::{EventKind, Tail};

    /// What the test processor saw in one `process` call.
    #[derive(Debug, Clone, PartialEq)]
    struct Call {
        frames: usize,
        event_offsets: Vec<u32>,
        position_samples: Option<i64>,
        sidechain_peak: f32,
    }

    /// Halves the audio, plays one note per call, and writes down what it was given.
    #[derive(Default)]
    struct Recorder {
        calls: Vec<Call>,
        latency: u32,
        prepared_for: usize,
    }

    impl Processor for Recorder {
        type Settings = ();

        fn prepare(&mut self, spec: ProcessSpec) {
            self.prepared_for = spec.max_block_size;
        }

        fn reset(&mut self) {}

        fn process(&mut self, audio: &mut [&mut [f32]], ctx: &mut ProcessContext<'_>, _: &()) {
            let frames = num_frames(audio);
            assert!(frames <= self.prepared_for, "{frames} frames, prepared for fewer");
            for channel in audio.iter_mut() {
                for sample in channel.iter_mut() {
                    *sample *= 0.5;
                }
            }
            self.calls.push(Call {
                frames,
                event_offsets: ctx.events.iter().map(|event| event.offset).collect(),
                position_samples: ctx.transport.position_samples,
                sidechain_peak: (0..frames)
                    .map(|frame| ctx.sidechain.peak_at(frame))
                    .fold(0.0, f32::max),
            });
            ctx.events_out.push(Event::note_on(1, 60, 1.0));
        }

        fn latency_samples(&self) -> u32 {
            self.latency
        }

        fn tail(&self) -> Tail {
            Tail::Samples(100)
        }
    }

    fn core(max_block_size: usize) -> Core<Recorder> {
        let mut core = Core::new(Recorder::default());
        core.prepare(ProcessSpec::new(48_000.0, max_block_size, 2), false);
        core
    }

    /// Runs one host block of `frames` frames of ones through `core`.
    fn run(
        core: &mut Core<Recorder>,
        frames: usize,
        events: &mut [Event],
        bypassed: Option<bool>,
    ) -> (Vec<Vec<f32>>, Vec<Event>) {
        let mut audio = vec![vec![1.0; frames]; 2];
        let mut sidechain = [vec![0.25; frames]];
        let mut sent = Vec::new();
        {
            let mut channels: Vec<&mut [f32]> = audio.iter_mut().map(Vec::as_mut_slice).collect();
            let mut side: Vec<&mut [f32]> = sidechain.iter_mut().map(Vec::as_mut_slice).collect();
            core.process(
                &mut channels,
                Some(&mut side),
                Transport::playing_at(120.0),
                events,
                &(),
                bypassed,
                &mut |event| sent.push(event),
            );
        }
        (audio, sent)
    }

    #[test]
    fn a_normal_block_goes_straight_through() {
        let mut core = core(64);
        let mut events = [Event::note_on(3, 60, 1.0), Event::note_off(40, 60)];
        let (audio, sent) = run(&mut core, 64, &mut events, None);

        assert_eq!(audio[0], vec![0.5; 64]);
        assert_eq!(audio[1], vec![0.5; 64]);
        let calls = &core.processor.inner().calls;
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].frames, 64);
        assert_eq!(calls[0].event_offsets, [3, 40]);
        assert_eq!(calls[0].sidechain_peak, 0.25);
        assert_eq!(sent, [Event::note_on(1, 60, 1.0)]);
    }

    #[test]
    fn a_block_longer_than_promised_is_cut_into_pieces() {
        let mut core = core(64);
        let mut events = [
            Event::note_on(0, 60, 1.0),
            Event::note_on(63, 61, 1.0),
            Event::note_on(64, 62, 1.0),
            Event::note_on(149, 63, 1.0),
        ];
        let (audio, sent) = run(&mut core, 150, &mut events, None);

        assert_eq!(audio[0], vec![0.5; 150], "every sample was processed exactly once");
        let calls = &core.processor.inner().calls;
        let frames: Vec<usize> = calls.iter().map(|call| call.frames).collect();
        assert_eq!(frames, [64, 64, 22]);

        // Events arrive in the piece they fall into, timed from the start of that piece.
        assert_eq!(calls[0].event_offsets, [0, 63]);
        assert_eq!(calls[1].event_offsets, [0]);
        assert_eq!(calls[2].event_offsets, [21]);

        // The clock moves on from piece to piece.
        let positions: Vec<Option<i64>> = calls.iter().map(|call| call.position_samples).collect();
        assert_eq!(positions, [Some(0), Some(64), Some(128)]);
        assert!(calls.iter().all(|call| call.sidechain_peak == 0.25), "the sidechain is cut too");

        // Outgoing events are timed from the start of the host's block again.
        let offsets: Vec<u32> = sent.iter().map(|event| event.offset).collect();
        assert_eq!(offsets, [1, 65, 129]);
    }

    #[test]
    fn events_past_the_end_of_the_block_still_arrive() {
        let mut core = core(64);
        let mut events = [Event::note_on(500, 60, 1.0)];
        run(&mut core, 100, &mut events, None);
        let calls = &core.processor.inner().calls;
        assert_eq!(calls[0].event_offsets, [] as [u32; 0]);
        assert_eq!(calls[1].event_offsets, [35], "moved to the last sample of the last piece");
    }

    #[test]
    fn bypass_passes_the_input_through_and_the_level_is_measured_after_it() {
        let mut core = core(64);
        // Let the bypass fade finish, then look at a whole block.
        for _ in 0..40 {
            run(&mut core, 64, &mut [], Some(true));
        }
        let (audio, _) = run(&mut core, 64, &mut [], Some(true));
        assert_eq!(audio[0], vec![1.0; 64]);
        assert_eq!(&*core.level.take(), &[1.0, 1.0]);

        for _ in 0..40 {
            run(&mut core, 64, &mut [], Some(false));
        }
        core.level.take();
        let (audio, _) = run(&mut core, 64, &mut [], Some(false));
        assert_eq!(audio[0], vec![0.5; 64]);
        assert_eq!(&*core.level.take(), &[0.5, 0.5]);
    }

    #[test]
    fn an_empty_block_is_ignored() {
        let mut core = core(64);
        let (_, sent) = run(&mut core, 0, &mut [], None);
        assert!(core.processor.inner().calls.is_empty());
        assert!(sent.is_empty());
    }

    #[test]
    fn the_drum_loop_replaces_the_input_when_asked_for() {
        let mut core = Core::new(Recorder::default());
        core.prepare(ProcessSpec::new(48_000.0, 4800, 2), true);
        let (audio, _) = run(&mut core, 4800, &mut [], None);
        let loudest = audio[0].iter().fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
        assert!(loudest > 0.01, "drums are playing");
        assert!(audio[0].iter().any(|sample| (sample - 0.5).abs() > 1e-3), "not the test's ones");
    }

    #[test]
    fn outgoing_event_kinds_survive() {
        let mut core = core(64);
        let (_, sent) = run(&mut core, 64, &mut [], None);
        assert!(matches!(sent[0].kind, EventKind::NoteOn { .. }));
    }
}
