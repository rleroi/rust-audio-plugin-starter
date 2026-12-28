//! Filters: making some frequencies louder or quieter than others.
//!
//! | Filter | Slope | Good for |
//! |---|---|---|
//! | [`OnePole`] | gentle (6 dB per octave) | taking the edge off: damping in a delay, smoothing a control signal |
//! | [`DcBlocker`] | - | removing a constant offset after distortion |
//! | [`Biquad`] | 12 dB per octave, or a bell or shelf | equalizers, tone controls, crossovers |
//! | [`Svf`] | 12 dB per octave, with resonance | synthesizer filters: anything whose cutoff moves |
//! | [`Fir`] | as steep as it is long | short linear-phase lowpass and highpass filters: crossovers |
//! | `LinearPhaseFilter` | any curve you give it | linear-phase equalizers (needs the `fft` feature) |
//!
//! The first four answer at once but shift frequencies near their cutoff in time against
//! each other. The last two shift nothing ("linear phase") and are late as a whole instead:
//! they have latency, which the plugin has to report.

mod biquad;
mod fir;
#[cfg(feature = "fft")]
mod linear_phase;
mod one_pole;
mod svf;

pub use biquad::{BUTTERWORTH_Q, Biquad, Coefficients};
pub use fir::Fir;
#[cfg(feature = "fft")]
pub use linear_phase::LinearPhaseFilter;
pub use one_pole::{DcBlocker, OnePole};
pub use svf::{Svf, SvfOutput};
