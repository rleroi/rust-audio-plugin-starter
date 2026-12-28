//! The audio side of the plugin: four filters in a row, one per band.
//!
//! Plain Rust, no plugin framework: `tests/dsp.rs` runs this without a DAW.

use dsp_kit::filters::{BUTTERWORTH_Q, Biquad, Coefficients};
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
    /// The filter that does what this band says.
    ///
    /// The DSP runs the audio through it, and the editor asks it for the curve to draw
    /// (`Coefficients::gain_db_at`). Both get it from this one function, so what you see is
    /// what you hear.
    pub fn filter(&self, sample_rate: f32) -> Coefficients {
        let Band { frequency_hz, gain_db, q, .. } = *self;
        match self.kind {
            Kind::LowShelf => Coefficients::low_shelf(frequency_hz, q, gain_db, sample_rate),
            Kind::Bell => Coefficients::peak(frequency_hz, q, gain_db, sample_rate),
            Kind::HighShelf => Coefficients::high_shelf(frequency_hz, q, gain_db, sample_rate),
        }
    }

    /// How long the band keeps ringing after the sound has stopped, in seconds.
    ///
    /// A filter is a resonator: it swings on for a while. The narrower the band and the lower
    /// its frequency, the longer; a large gain adds to that. This is the time in which the
    /// ringing falls by 100 dB, on the safe side for every kind of band.
    pub fn ring_seconds(&self) -> f32 {
        3.7 * self.q * db_to_gain(self.gain_db.abs() / 2.0) / self.frequency_hz.max(1.0)
    }
}

/// The curve of the whole equalizer: how much louder or quieter a tone of `frequency_hz`
/// comes out of these `filters` in a row, in dB.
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

/// One band at work: its filters, and its settings on their way to where they should be.
#[derive(Debug)]
struct BandFilter {
    frequency: Smoother,
    gain_db: Smoother,
    q: Smoother,
    /// What the filters are set to right now.
    current: Option<Band>,
    /// One filter per channel: the memory of a filter belongs to one stream of samples.
    filters: Vec<Biquad>,
}

impl BandFilter {
    fn new() -> Self {
        Self {
            // A frequency glides by ratio (an octave takes as long as any other octave), a
            // gain in dB glides evenly.
            frequency: Smoother::logarithmic(Equalizer::GLIDE_MS),
            gain_db: Smoother::linear(Equalizer::GLIDE_MS),
            q: Smoother::logarithmic(Equalizer::GLIDE_MS),
            current: None,
            filters: Vec::new(),
        }
    }

    /// Make the filters match where the settings have glided to.
    fn update(&mut self, kind: Kind, sample_rate: f32) {
        let now = Band {
            kind,
            frequency_hz: self.frequency.current(),
            gain_db: self.gain_db.current(),
            q: self.q.current(),
        };
        // Nothing has moved, which is most of the time: the filters are still right.
        if self.current == Some(now) {
            return;
        }
        let coefficients = now.filter(sample_rate);
        for filter in &mut self.filters {
            filter.set(coefficients);
        }
        self.current = Some(now);
    }

    fn advance(&mut self, num_samples: usize) {
        self.frequency.skip(num_samples);
        self.gain_db.skip(num_samples);
        self.q.skip(num_samples);
    }

    fn reset(&mut self) {
        self.frequency.reset();
        self.gain_db.reset();
        self.q.reset();
        for filter in &mut self.filters {
            filter.reset();
        }
    }
}

#[derive(Debug)]
pub struct Equalizer {
    sample_rate: f32,
    bands: [BandFilter; BANDS],
    /// How many samples to go until the filters are worked out again.
    until_update: usize,
    output: Smoother,
    /// Scratch space: the output gain for every sample of a block.
    gains: Vec<f32>,
    /// The latest output, for the spectrum in the editor.
    scope: Scope,
    /// Tells the editor the sample rate: its curve depends on it.
    shown_sample_rate: Readout,
}

impl Default for Equalizer {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            bands: std::array::from_fn(|_| BandFilter::new()),
            until_update: 0,
            output: Smoother::linear(20.0),
            gains: Vec::new(),
            // Made here and not in `prepare`: the editor gets its handle when the plugin is
            // created, and that handle has to stay valid.
            scope: Scope::new(SCOPE_SAMPLES),
            shown_sample_rate: Readout::new(),
        }
    }
}

impl Equalizer {
    /// How long a band takes to glide to a new setting, in milliseconds. Long enough not to
    /// crackle when a handle is dragged, short enough to feel direct.
    const GLIDE_MS: f32 = 30.0;

    /// The filters are worked out again once per this many samples while a setting glides.
    ///
    /// Working out a filter takes a sine, a cosine and a power: too much to do for every
    /// sample, and there is no need to. Sixteen samples is a third of a millisecond.
    const UPDATE_EVERY: usize = 16;

    /// A handle for the editor: the latest output samples.
    pub fn scope(&self) -> Scope {
        self.scope.clone()
    }

    /// A handle for the editor: the sample rate in Hz. Zero until the host has set one.
    pub fn sample_rate(&self) -> Readout {
        self.shown_sample_rate.clone()
    }
}

impl Processor for Equalizer {
    type Settings = Settings;

    fn prepare(&mut self, spec: ProcessSpec) {
        self.sample_rate = spec.sample_rate;
        self.shown_sample_rate.set(spec.sample_rate);
        for band in &mut self.bands {
            band.frequency.prepare(spec.sample_rate);
            band.gain_db.prepare(spec.sample_rate);
            band.q.prepare(spec.sample_rate);
            band.filters.resize(spec.num_channels, Biquad::new());
            // The same band is another filter at another sample rate.
            band.current = None;
        }
        self.output.prepare(spec.sample_rate);
        self.gains.resize(spec.max_block_size, 1.0);
        self.reset();
    }

    fn reset(&mut self) {
        for band in &mut self.bands {
            band.reset();
        }
        self.until_update = 0;
        self.output.reset();
    }

    fn process(
        &mut self,
        audio: &mut [&mut [f32]],
        _ctx: &mut ProcessContext<'_>,
        settings: &Settings,
    ) {
        for (band, wanted) in self.bands.iter_mut().zip(&settings.bands) {
            band.frequency.set_target(wanted.frequency_hz);
            band.gain_db.set_target(wanted.gain_db);
            band.q.set_target(wanted.q);
        }
        self.output.set_target(settings.output);

        // Go through the block in stretches of at most `UPDATE_EVERY` samples, and bring
        // the filters up to date at the start of each. The count runs on from one block to
        // the next, so the result does not depend on how the host cuts up the audio.
        let frames = num_frames(audio).min(self.gains.len());
        let mut start = 0;
        while start < frames {
            if self.until_update == 0 {
                for (band, wanted) in self.bands.iter_mut().zip(&settings.bands) {
                    band.update(wanted.kind, self.sample_rate);
                }
                self.until_update = Self::UPDATE_EVERY;
            }
            let end = (start + self.until_update).min(frames);

            for (index, channel) in audio.iter_mut().enumerate() {
                // One band after the other: each works on what the one before made of it.
                for band in &mut self.bands {
                    if let Some(filter) = band.filters.get_mut(index) {
                        for sample in &mut channel[start..end] {
                            *sample = filter.process(*sample);
                        }
                    }
                }
            }

            for band in &mut self.bands {
                band.advance(end - start);
            }
            self.until_update -= end - start;
            start = end;
        }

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

    fn tail(&self) -> Tail {
        // Each band rings on for a while, one after the other.
        let seconds: f32 =
            self.bands.iter().filter_map(|band| band.current).map(|band| band.ring_seconds()).sum();
        Tail::Samples((seconds * self.sample_rate) as u32)
    }
}
