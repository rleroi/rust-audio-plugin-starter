//! The audio side of the plugin: one long filter that has the curve of all four bands.
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.
//!
//! Compare with `examples/eq/src/dsp.rs`. The bands and their curve are the same. What is
//! different is how the curve gets into the sound:
//!
//! - There, four small filters in a row. They answer at once, and shift frequencies around
//!   each band in time against each other.
//! - Here, the curve is handed to a [`LinearPhaseFilter`]. It shifts nothing against
//!   anything, and is late as a whole instead: this plugin has **latency**.

use dsp_kit::filters::{BUTTERWORTH_Q, Coefficients, LinearPhaseFilter};
use dsp_kit::math::db_to_gain;
use dsp_kit::{ProcessContext, ProcessSpec, Processor, Readout, Scope, Smoother, Tail, num_frames};

/// How many bands the equalizer has.
pub const BANDS: usize = 4;
/// How many samples the editor can look back: enough for the spectrum behind its curve.
pub const SCOPE_SAMPLES: usize = 4096;

/// What a band does to the sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Everything below the frequency gets louder or quieter.
    LowShelf,
    /// A region around the frequency gets louder or quieter.
    Bell,
    /// Everything above the frequency gets louder or quieter.
    HighShelf,
}

/// The kind of each band, from low to high.
pub const KINDS: [Kind; BANDS] = [Kind::LowShelf, Kind::Bell, Kind::Bell, Kind::HighShelf];

/// One band: what it does, where, by how much and how wide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub kind: Kind,
    pub frequency_hz: f32,
    /// Louder (above zero) or quieter (below), in dB.
    pub gain_db: f32,
    /// How narrow a bell is, or how steep a shelf: higher is narrower and steeper.
    pub q: f32,
}

impl Band {
    /// The shape of this band, as the formula of an ordinary filter.
    ///
    /// No audio ever runs through it here. It is only asked how loud each frequency would
    /// come out (`Coefficients::gain_db_at`): that is the curve, for the DSP and for the
    /// editor alike.
    pub fn filter(&self, sample_rate: f32) -> Coefficients {
        let Band { frequency_hz, gain_db, q, .. } = *self;
        match self.kind {
            Kind::LowShelf => Coefficients::low_shelf(frequency_hz, q, gain_db, sample_rate),
            Kind::Bell => Coefficients::peak(frequency_hz, q, gain_db, sample_rate),
            Kind::HighShelf => Coefficients::high_shelf(frequency_hz, q, gain_db, sample_rate),
        }
    }
}

/// The curve of the whole equalizer: how much louder or quieter a tone of `frequency_hz`
/// comes out, in dB.
pub fn response_db(filters: &[Coefficients], frequency_hz: f32, sample_rate: f32) -> f32 {
    filters.iter().map(|filter| filter.gain_db_at(frequency_hz, sample_rate)).sum()
}

/// What the DSP needs to know for one block of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub bands: [Band; BANDS],
    /// The output level as a gain factor (`1.0` changes nothing).
    pub output: f32,
    /// Whether the editor is open. If not, nobody looks at the spectrum, and there is no
    /// point in copying audio for it.
    pub watched: bool,
}

impl Default for Settings {
    /// An equalizer that changes nothing: every band at 0 dB.
    fn default() -> Self {
        let band = |index: usize, frequency_hz: f32| {
            let q = if KINDS[index] == Kind::Bell { 1.0 } else { BUTTERWORTH_Q };
            Band { kind: KINDS[index], frequency_hz, gain_db: 0.0, q }
        };
        Self {
            bands: [band(0, 100.0), band(1, 400.0), band(2, 2_500.0), band(3, 8_000.0)],
            output: 1.0,
            watched: true,
        }
    }
}

#[derive(Debug)]
pub struct LinearEqualizer {
    sample_rate: f32,
    filter: LinearPhaseFilter,
    /// The bands whose curve the filter has now. `None`: it has not been given one yet.
    shaped: Option<[Band; BANDS]>,
    output: Smoother,
    /// Scratch space: the output gain for every sample of a block.
    gains: Vec<f32>,
    /// The latest output, for the spectrum in the editor.
    scope: Scope,
    /// Tells the editor the sample rate: its curve depends on it.
    shown_sample_rate: Readout,
}

impl Default for LinearEqualizer {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            filter: LinearPhaseFilter::new(),
            shaped: None,
            output: Smoother::linear(20.0),
            gains: Vec::new(),
            // Made here and not in `prepare`: the editor gets its handle when the plugin is
            // created, and that handle has to stay valid.
            scope: Scope::new(SCOPE_SAMPLES),
            shown_sample_rate: Readout::new(),
        }
    }
}

impl LinearEqualizer {
    /// A handle for the editor: the latest output samples.
    pub fn scope(&self) -> Scope {
        self.scope.clone()
    }

    /// A handle for the editor: the sample rate in Hz. Zero until the host has set one.
    pub fn sample_rate(&self) -> Readout {
        self.shown_sample_rate.clone()
    }
}

impl Processor for LinearEqualizer {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        self.shown_sample_rate.set(spec.sample_rate);
        // Allocates everything the filter will ever need, and leaves it changing nothing.
        self.filter.prepare(spec);
        self.shaped = None;
        self.output.prepare(spec.sample_rate);
        self.gains.resize(spec.max_block_size, 1.0);
        self.reset();
    }

    fn reset(&mut self) {
        self.filter.reset();
        self.output.reset();
    }

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        _ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        // Giving the filter a curve is work (it is asked about at two thousand
        // frequencies), so only when a band has moved. There is no need to let the bands
        // glide here: the filter fades from the old curve to the new one by itself.
        if self.shaped != Some(settings.bands) {
            let sample_rate = self.sample_rate;
            let filters = settings.bands.map(|band| band.filter(sample_rate));
            self.filter.set_response(|hz| db_to_gain(response_db(&filters, hz, sample_rate)));
            self.shaped = Some(settings.bands);
        }

        self.filter.process(audio);

        let frames = num_frames(audio).min(self.gains.len());
        self.output.set_target(settings.output);
        let gains = &mut self.gains[..frames];
        self.output.fill(gains);
        for channel in audio.iter_mut() {
            for (sample, gain) in channel.iter_mut().zip(gains.iter()) {
                *sample *= gain;
            }
        }

        if settings.watched {
            self.scope.write_mono(audio);
        }
    }

    /// The output is late by this much. The host moves every other track by the same
    /// amount, so that nobody hears it.
    ///
    /// It is the same whatever the bands are set to. A latency that changed while the song
    /// plays would make the host stop and line everything up again.
    fn latency_samples(&self) -> u32 {
        self.filter.latency_samples()
    }

    fn tail(&self) -> Tail {
        // What went in last still has to come out, with its ringing.
        Tail::Samples(self.filter.tail_samples())
    }
}
