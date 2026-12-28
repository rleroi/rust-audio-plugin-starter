//! The output level of a plugin, measured for free.

use dsp_kit::Meter;
use dsp_kit::meter::peak;
use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many channels are measured. More than two are folded into "left" and "right" bars
/// being the first two channels.
const CHANNELS: usize = 2;

/// The peak level of what the plugin puts out, for a level meter in the editor.
///
/// The [`Engine`](crate::Engine) measures it after every block, so your DSP does not have to.
/// Get a handle with [`Engine::output_level`](crate::Engine::output_level) and give it to the
/// editor: it is a couple of atomic numbers, safe to read while audio is running.
///
/// For any *other* level you want to show (gain reduction, an envelope, an input), report it
/// from your DSP through a [`dsp_kit::Meter`] in the same way.
#[derive(Debug, Clone, Default)]
pub struct OutputLevel {
    meters: [Meter; CHANNELS],
    channels: Arc<AtomicUsize>,
}

impl OutputLevel {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many channels the plugin is going to put out. Known from the moment the host
    /// activates the plugin; until then the meter shows two bars.
    pub(crate) fn set_channels(&self, channels: usize) {
        self.channels.store(channels.min(CHANNELS), Ordering::Relaxed);
    }

    /// Audio thread: measure a block of output.
    pub(crate) fn report(&self, audio: &[&mut [f32]]) {
        for (meter, channel) in self.meters.iter().zip(audio) {
            meter.report(peak(channel));
        }
    }

    /// GUI: the highest level of each channel since the last call, as linear amplitudes
    /// (1.0 = full scale). One value for mono, two for stereo.
    pub fn take(&self) -> Peaks {
        let count = match self.channels.load(Ordering::Relaxed) {
            0 => CHANNELS, // not known yet: stereo is the usual case
            channels => channels,
        };
        Peaks { values: [self.meters[0].take(), self.meters[1].take()], count }
    }
}

/// The result of [`OutputLevel::take`]: use it wherever a `&[f32]` of levels is expected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Peaks {
    values: [f32; CHANNELS],
    count: usize,
}

impl Deref for Peaks {
    type Target = [f32];

    fn deref(&self) -> &[f32] {
        &self.values[..self.count]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_one_peak_per_channel_until_taken() {
        let level = OutputLevel::new();
        let for_gui = level.clone();

        let (mut left, mut right) = ([0.1, -0.6, 0.2], [0.0, 0.3, 0.0]);
        level.report(&[&mut left, &mut right]);
        assert_eq!(&*for_gui.take(), &[0.6, 0.3]);
        assert_eq!(&*for_gui.take(), &[0.0, 0.0], "nothing new was reported");

        // A mono plugin: one bar.
        level.set_channels(1);
        let mut mono = [0.5, 0.0];
        level.report(&[&mut mono]);
        assert_eq!(&*for_gui.take(), &[0.5]);
    }
}
