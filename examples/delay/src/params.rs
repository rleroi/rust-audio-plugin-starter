//! The parameters: everything the user and the host can change.

use crate::dsp::{LONGEST_SECONDS, Settings, Time};
use nice_plug::prelude::*;
use plugin_kit::params::{
    NoteLength, bypass_param, freq_param, note_length_param, percent_param, percent_param_in,
    time_param,
};

#[derive(Params)]
pub struct DelayParams {
    #[id = "time"]
    pub time: FloatParam,

    /// Follow the tempo of the song instead of `time`.
    #[id = "sync"]
    pub sync: BoolParam,

    /// The delay time when `sync` is on, as a note length.
    #[id = "note"]
    pub note: EnumParam<NoteLength>,

    #[id = "feedback"]
    pub feedback: FloatParam,

    #[id = "damping"]
    pub damping: FloatParam,

    #[id = "pingpong"]
    pub ping_pong: BoolParam,

    #[id = "mix"]
    pub mix: FloatParam,

    #[id = "bypass"]
    pub bypass: BoolParam,
}

/// The most feedback the knob allows. At 100 % the echoes would never fade.
pub const MOST_FEEDBACK: f32 = 0.95;

impl Default for DelayParams {
    fn default() -> Self {
        Self {
            time: time_param("Time", 250.0, 10.0..=LONGEST_SECONDS * 1000.0),
            sync: BoolParam::new("Sync", false),
            note: note_length_param("Note", NoteLength::EighthDotted),
            feedback: percent_param_in("Feedback", 0.4, 0.0..=MOST_FEEDBACK),
            damping: freq_param("Damping", 6_000.0, 500.0..=20_000.0),
            ping_pong: BoolParam::new("Ping-pong", false),
            mix: percent_param("Mix", 0.35),
            bypass: bypass_param(),
        }
    }
}

impl DelayParams {
    /// The current values, in the form the DSP works with.
    pub fn settings(&self) -> Settings {
        Settings {
            time: if self.sync.value() {
                Time::Synced(self.note.value().note_value())
            } else {
                Time::Ms(self.time.value())
            },
            feedback: self.feedback.value(),
            damping_hz: self.damping.value(),
            ping_pong: self.ping_pong.value(),
            mix: self.mix.value(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_of_parameters_and_dsp_agree() {
        assert_eq!(DelayParams::default().settings(), Settings::default());
    }
}
