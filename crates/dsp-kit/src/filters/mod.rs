//! Filters: making some frequencies louder or quieter than others.
//!
//! | Filter | Slope | Good for |
//! |---|---|---|
//! | [`OnePole`] | gentle (6 dB per octave) | taking the edge off: damping in a delay, smoothing a control signal |
//! | [`DcBlocker`] | - | removing a constant offset after distortion |
//! | [`Biquad`] | 12 dB per octave, or a bell or shelf | equalizers, tone controls, crossovers |
//! | [`Svf`] | 12 dB per octave, with resonance | synthesizer filters: anything whose cutoff moves |

mod biquad;
mod one_pole;
mod svf;

pub use biquad::{BUTTERWORTH_Q, Biquad, Coefficients};
pub use one_pole::{DcBlocker, OnePole};
pub use svf::{Svf, SvfOutput};
