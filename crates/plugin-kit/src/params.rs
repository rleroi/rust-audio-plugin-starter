//! Ready-made parameters: the right range, feel and text for the usual kinds of value.
//!
//! A parameter is more than a number. It has a range, a way of spreading that range over the
//! travel of a knob (nobody wants half of a frequency knob to cover 10 kHz to 20 kHz), text
//! for the host's automation lane, and a way to read back what a user types. The functions
//! here get those details right so `params.rs` of a plugin stays short:
//!
//! ```
//! use nice_plug::prelude::*;
//! use plugin_kit::params::{bypass_param, db_param, freq_param, percent_param};
//!
//! #[derive(Params)]
//! pub struct FilterParams {
//!     #[id = "cutoff"]
//!     pub cutoff: FloatParam,
//!     #[id = "mix"]
//!     pub mix: FloatParam,
//!     #[id = "output"]
//!     pub output: FloatParam,
//!     #[id = "bypass"]
//!     pub bypass: BoolParam,
//! }
//!
//! impl Default for FilterParams {
//!     fn default() -> Self {
//!         Self {
//!             cutoff: freq_param("Cutoff", 1_000.0, 20.0..=20_000.0),
//!             mix: percent_param("Mix", 1.0),
//!             output: db_param("Output", 0.0, -24.0..=24.0),
//!             bypass: bypass_param(),
//!         }
//!     }
//! }
//! ```
//!
//! ## The value you get is the value you see
//!
//! `params.cutoff.value()` is in Hz, `params.output.value()` in dB, `params.mix.value()` a
//! fraction from 0 to 1. Convert in `params.rs` when building the settings for your DSP
//! (`dsp_kit::math::db_to_gain`), so the DSP only ever sees numbers it can use directly.
//!
//! ## Smoothing
//!
//! These parameters are not smoothed by the framework. Smooth in your DSP with
//! [`dsp_kit::Smoother`] instead: it then behaves the same in tests, in the standalone app and
//! in a DAW.
//!
//! Anything these functions return is an ordinary framework parameter, so you can keep
//! chaining its own methods: `db_param(..).with_unit(" dBFS")`, `.non_automatable()`, ...

use dsp_kit::NoteValue;
use nice_plug::prelude::{BoolParam, Enum, EnumParam, FloatParam, FloatRange, IntParam, IntRange};
use std::ops::RangeInclusive;
use std::sync::Arc;

/// A level in decibels, such as a gain, a threshold or an output trim.
///
/// The value is in dB, spread evenly over the knob (decibels already match how we hear).
///
/// ```
/// use plugin_kit::params::db_param;
///
/// let gain = db_param("Gain", 3.0, -30.0..=30.0);
/// assert_eq!(gain.value(), 3.0);
/// assert_eq!(gain.to_string(), "+3.0 dB");
///
/// // A range that only goes up from zero has no use for the plus sign.
/// let drive = db_param("Drive", 12.0, 0.0..=36.0);
/// assert_eq!(drive.to_string(), "12.0 dB");
/// ```
pub fn db_param(name: &str, default_db: f32, range_db: RangeInclusive<f32>) -> FloatParam {
    let range = FloatRange::Linear { min: *range_db.start(), max: *range_db.end() };
    let goes_below_zero = *range_db.start() < 0.0;
    FloatParam::new(name, default_db, range)
        .with_unit(" dB")
        .with_step_size(0.1)
        .with_value_to_string(Arc::new(move |db| {
            let text = format_db(db);
            if goes_below_zero { text } else { text.trim_start_matches('+').to_owned() }
        }))
        .with_string_to_value(Arc::new(parse_db))
}

/// A frequency in Hz, such as a filter cutoff.
///
/// The value is in Hz. The knob gives low frequencies as much room as high ones: its middle
/// position is the frequency halfway in pitch between the two ends.
///
/// ```
/// let cutoff = plugin_kit::params::freq_param("Cutoff", 1_000.0, 20.0..=20_000.0);
/// assert_eq!(cutoff.value(), 1_000.0);
/// ```
pub fn freq_param(name: &str, default_hz: f32, range_hz: RangeInclusive<f32>) -> FloatParam {
    FloatParam::new(name, default_hz, ratio_range(*range_hz.start(), *range_hz.end()))
        .with_value_to_string(Arc::new(format_hz))
        .with_string_to_value(Arc::new(parse_hz))
}

/// A duration in milliseconds, such as an attack time or a delay time.
///
/// The value is in ms. Short times get more of the knob's travel than long ones, because the
/// difference between 5 and 10 ms matters as much as the one between 500 ms and a second.
///
/// ```
/// let attack = plugin_kit::params::time_param("Attack", 10.0, 0.1..=500.0);
/// assert_eq!(attack.value(), 10.0);
/// ```
pub fn time_param(name: &str, default_ms: f32, range_ms: RangeInclusive<f32>) -> FloatParam {
    FloatParam::new(name, default_ms, ratio_range(*range_ms.start(), *range_ms.end()))
        .with_value_to_string(Arc::new(format_ms))
        .with_string_to_value(Arc::new(parse_ms))
}

/// An amount from nothing to everything, such as a dry/wet mix or a depth.
///
/// The value is a fraction: `0.0` is shown as 0 %, `1.0` as 100 %.
///
/// ```
/// let mix = plugin_kit::params::percent_param("Mix", 0.5);
/// assert_eq!(mix.value(), 0.5);
/// assert_eq!(mix.to_string(), "50 %");
/// ```
pub fn percent_param(name: &str, default_fraction: f32) -> FloatParam {
    percent_param_in(name, default_fraction, 0.0..=1.0)
}

/// Like [`percent_param`], for amounts that do not run from 0 to 100 %: a feedback that
/// stops at 95 %, a width that goes up to 200 %.
///
/// ```
/// let feedback = plugin_kit::params::percent_param_in("Feedback", 0.4, 0.0..=0.95);
/// assert_eq!(feedback.to_string(), "40 %");
/// ```
pub fn percent_param_in(
    name: &str,
    default_fraction: f32,
    range_fraction: RangeInclusive<f32>,
) -> FloatParam {
    let range = FloatRange::Linear { min: *range_fraction.start(), max: *range_fraction.end() };
    FloatParam::new(name, default_fraction, range)
        .with_unit(" %")
        .with_value_to_string(Arc::new(|fraction| format!("{:.0}", fraction * 100.0)))
        .with_string_to_value(Arc::new(|text| Some(leading_number(text)?.0 / 100.0)))
}

/// An amount that goes both ways from a neutral middle, such as a stereo width offset or a
/// pitch-bend depth.
///
/// The value runs from `-1.0` (shown as -100 %) through `0.0` to `1.0` (+100 %). Draw it with
/// a bipolar knob (`knob(&params.width).bipolar()`).
pub fn bipolar_param(name: &str, default_fraction: f32) -> FloatParam {
    FloatParam::new(name, default_fraction, FloatRange::Linear { min: -1.0, max: 1.0 })
        .with_unit(" %")
        .with_value_to_string(Arc::new(|fraction| {
            let percent = (fraction * 100.0).round();
            if percent == 0.0 { "0".to_owned() } else { format!("{percent:+.0}") }
        }))
        .with_string_to_value(Arc::new(|text| Some(leading_number(text)?.0 / 100.0)))
}

/// A position between left and right.
///
/// The value runs from `-1.0` (hard left, shown as "100L") through `0.0` ("C") to `1.0`
/// ("100R").
pub fn pan_param(name: &str) -> FloatParam {
    FloatParam::new(name, 0.0, FloatRange::Linear { min: -1.0, max: 1.0 })
        .with_value_to_string(Arc::new(format_pan))
        .with_string_to_value(Arc::new(parse_pan))
}

/// A plain number that works by ratio, such as the Q of a filter (how narrow it is) or the
/// ratio of a compressor.
///
/// Small values get as much of the knob as large ones: its middle position is the value
/// halfway *by ratio* between the two ends (for 0.1 to 10, that is 1).
///
/// ```
/// use plugin_kit::params::factor_param;
///
/// let q = factor_param("Q", 0.71, 0.1..=10.0);
/// assert_eq!(q.to_string(), "0.71");
/// // A unit of your own goes after the number.
/// let ratio = factor_param("Ratio", 4.0, 1.0..=20.0).with_unit(":1");
/// assert_eq!(ratio.to_string(), "4.00:1");
/// ```
pub fn factor_param(name: &str, default: f32, range: RangeInclusive<f32>) -> FloatParam {
    FloatParam::new(name, default, ratio_range(*range.start(), *range.end()))
        .with_value_to_string(Arc::new(format_factor))
        .with_string_to_value(Arc::new(|text| Some(leading_number(text)?.0)))
}

/// A whole number, such as a number of voices or a transposition in semitones.
///
/// ```
/// let voices = plugin_kit::params::int_param("Voices", 8, 1..=16);
/// assert_eq!(voices.value(), 8);
/// ```
pub fn int_param(name: &str, default: i32, range: RangeInclusive<i32>) -> IntParam {
    IntParam::new(name, default, IntRange::Linear { min: *range.start(), max: *range.end() })
}

/// A choice between the variants of an `enum`, shown as a menu or a row of buttons.
///
/// ```
/// use nice_plug::prelude::*;
///
/// #[derive(Enum, PartialEq, Clone, Copy)]
/// pub enum Mode {
///     Clean,
///     Warm,
///     #[name = "Very hot"] // the text on screen, if the variant's own name will not do
///     VeryHot,
/// }
///
/// let mode = plugin_kit::params::choice_param("Mode", Mode::Warm);
/// assert!(mode.value() == Mode::Warm);
/// ```
///
/// Add variants at the end, and give them an `#[id = "..."]` each if you ever want to reorder
/// or rename them: saved projects remember a choice by its id or else by its position.
pub fn choice_param<T: Enum + PartialEq + 'static>(name: &str, default: T) -> EnumParam<T> {
    EnumParam::new(name, default)
}

/// A note length for things that follow the tempo of the song: the time of a delay, the
/// speed of an LFO. Shown as `1/4`, `1/8 D` (dotted) or `1/8 T` (triplet).
///
/// ```
/// use dsp_kit::NoteValue;
/// use plugin_kit::params::{NoteLength, note_length_param};
///
/// let time = note_length_param("Time", NoteLength::EighthDotted);
/// assert_eq!(time.value().note_value(), NoteValue::EIGHTH.dotted());
/// ```
pub fn note_length_param(name: &str, default: NoteLength) -> EnumParam<NoteLength> {
    EnumParam::new(name, default)
}

/// The note lengths of [`note_length_param`], from long to short.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoteLength {
    #[id = "1/1"]
    #[name = "1/1"]
    Whole,
    #[id = "1/2"]
    #[name = "1/2"]
    Half,
    #[id = "1/4d"]
    #[name = "1/4 D"]
    QuarterDotted,
    #[id = "1/2t"]
    #[name = "1/2 T"]
    HalfTriplet,
    #[id = "1/4"]
    #[name = "1/4"]
    Quarter,
    #[id = "1/8d"]
    #[name = "1/8 D"]
    EighthDotted,
    #[id = "1/4t"]
    #[name = "1/4 T"]
    QuarterTriplet,
    #[id = "1/8"]
    #[name = "1/8"]
    Eighth,
    #[id = "1/16d"]
    #[name = "1/16 D"]
    SixteenthDotted,
    #[id = "1/8t"]
    #[name = "1/8 T"]
    EighthTriplet,
    #[id = "1/16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "1/16t"]
    #[name = "1/16 T"]
    SixteenthTriplet,
    #[id = "1/32"]
    #[name = "1/32"]
    ThirtySecond,
}

impl NoteLength {
    /// The same length as a [`NoteValue`], which knows how long that is at a tempo.
    pub fn note_value(self) -> NoteValue {
        match self {
            NoteLength::Whole => NoteValue::WHOLE,
            NoteLength::Half => NoteValue::HALF,
            NoteLength::HalfTriplet => NoteValue::HALF.triplet(),
            NoteLength::QuarterDotted => NoteValue::QUARTER.dotted(),
            NoteLength::Quarter => NoteValue::QUARTER,
            NoteLength::QuarterTriplet => NoteValue::QUARTER.triplet(),
            NoteLength::EighthDotted => NoteValue::EIGHTH.dotted(),
            NoteLength::Eighth => NoteValue::EIGHTH,
            NoteLength::EighthTriplet => NoteValue::EIGHTH.triplet(),
            NoteLength::SixteenthDotted => NoteValue::SIXTEENTH.dotted(),
            NoteLength::Sixteenth => NoteValue::SIXTEENTH,
            NoteLength::SixteenthTriplet => NoteValue::SIXTEENTH.triplet(),
            NoteLength::ThirtySecond => NoteValue::THIRTY_SECOND,
        }
    }
}

/// The bypass switch.
///
/// Marking it as *the* bypass parameter connects it to the bypass button the host shows for
/// every plugin, so the two stay in step.
pub fn bypass_param() -> BoolParam {
    BoolParam::new("Bypass", false).make_bypass()
}

/// A range in which equal knob travel means an equal *ratio* (an octave, a doubling), not an
/// equal difference: the middle of the knob is the geometric mean of the two ends.
///
/// A range that starts at zero has no geometric mean, so it gets a fixed curve that still
/// gives small values most of the room.
fn ratio_range(min: f32, max: f32) -> FloatRange {
    if min > 0.0 && max > min {
        let middle = (min * max).sqrt();
        let factor = 0.5_f32.ln() / ((middle - min) / (max - min)).ln();
        FloatRange::Skewed { min, max, factor }
    } else {
        FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-2.0) }
    }
}

// ---------------------------------------------------------------------------------------------
// Text. These are plain functions, so you can reuse them for parameters of your own.
// ---------------------------------------------------------------------------------------------

/// `-12.5`, `0.0`, `+3.0`: decibels with a sign, without the unit.
pub fn format_db(db: f32) -> String {
    // Never "-0.0" or "+0.0".
    if db.abs() < 0.05 { "0.0".to_owned() } else { format!("{db:+.1}") }
}

/// Reads `-6`, `-6 dB`, `+3db`.
pub fn parse_db(text: &str) -> Option<f32> {
    let (number, unit) = leading_number(text)?;
    matches!(unit.as_str(), "" | "db" | "dbfs").then_some(number)
}

/// `0.25 Hz`, `63.5 Hz`, `440 Hz`, `1.25 kHz`, `12.0 kHz`: about three significant digits.
pub fn format_hz(hz: f32) -> String {
    if hz < 9.995 {
        format!("{hz:.2} Hz")
    } else if hz < 99.95 {
        format!("{hz:.1} Hz")
    } else if hz.round() < 1000.0 {
        format!("{hz:.0} Hz")
    } else if hz < 9995.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{:.1} kHz", hz / 1000.0)
    }
}

/// Reads `440`, `440 Hz`, `1.2k`, `1.2 kHz`.
pub fn parse_hz(text: &str) -> Option<f32> {
    let (number, unit) = leading_number(text)?;
    match unit.as_str() {
        "" | "hz" => Some(number),
        "k" | "khz" => Some(number * 1000.0),
        _ => None,
    }
}

/// `0.50 ms`, `12.0 ms`, `250 ms`, `1.20 s`: about three significant digits.
pub fn format_ms(ms: f32) -> String {
    if ms < 9.995 {
        format!("{ms:.2} ms")
    } else if ms < 99.95 {
        format!("{ms:.1} ms")
    } else if ms.round() < 1000.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{:.2} s", ms / 1000.0)
    }
}

/// Reads `250`, `250 ms`, `1.2 s`.
pub fn parse_ms(text: &str) -> Option<f32> {
    let (number, unit) = leading_number(text)?;
    match unit.as_str() {
        "" | "ms" => Some(number),
        "s" | "sec" => Some(number * 1000.0),
        _ => None,
    }
}

/// `0.71`, `4.00`, `12.0`: about three significant digits.
pub fn format_factor(value: f32) -> String {
    if value < 9.995 { format!("{value:.2}") } else { format!("{value:.1}") }
}

/// `100L`, `C`, `30R`.
pub fn format_pan(pan: f32) -> String {
    let percent = (pan * 100.0).round();
    if percent < 0.0 {
        format!("{:.0}L", -percent)
    } else if percent > 0.0 {
        format!("{percent:.0}R")
    } else {
        "C".to_owned()
    }
}

/// Reads `30L`, `30 R`, `C`, and plain numbers from -100 to 100.
pub fn parse_pan(text: &str) -> Option<f32> {
    if matches!(text.trim().to_ascii_lowercase().as_str(), "c" | "center" | "centre") {
        return Some(0.0);
    }
    let (number, unit) = leading_number(text)?;
    match unit.as_str() {
        "l" | "left" => Some(-number.abs() / 100.0),
        "r" | "right" => Some(number.abs() / 100.0),
        "" | "%" => Some(number / 100.0),
        _ => None,
    }
}

/// Splits `" 1,5 kHz "` into `(1.5, "khz")`: the number a text starts with, and what follows
/// it in lower case. A comma works as a decimal separator too.
fn leading_number(text: &str) -> Option<(f32, String)> {
    let text = text.trim().replace(',', ".");
    let end = text
        .char_indices()
        .find(|(_, character)| !matches!(character, '0'..='9' | '.' | '+' | '-'))
        .map_or(text.len(), |(index, _)| index);
    let number = text[..end].parse().ok()?;
    Some((number, text[end..].trim().to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nice_plug::prelude::Param;

    #[test]
    fn decibels_read_naturally_and_parse_back() {
        assert_eq!(format_db(0.0), "0.0");
        assert_eq!(format_db(-0.01), "0.0");
        assert_eq!(format_db(3.0), "+3.0");
        assert_eq!(format_db(-12.54), "-12.5");
        assert_eq!(parse_db("-6"), Some(-6.0));
        assert_eq!(parse_db(" +3 dB "), Some(3.0));
        assert_eq!(parse_db("-6,5db"), Some(-6.5));
        assert_eq!(parse_db("loud"), None);
        assert_eq!(parse_db("3 Hz"), None);
    }

    #[test]
    fn frequencies_switch_to_kilohertz() {
        assert_eq!(format_hz(0.25), "0.25 Hz");
        assert_eq!(format_hz(63.52), "63.5 Hz");
        assert_eq!(format_hz(440.0), "440 Hz");
        assert_eq!(format_hz(999.7), "1.00 kHz");
        assert_eq!(format_hz(1250.0), "1.25 kHz");
        assert_eq!(format_hz(12_000.0), "12.0 kHz");
        assert_eq!(parse_hz("440"), Some(440.0));
        assert_eq!(parse_hz("440 Hz"), Some(440.0));
        assert_eq!(parse_hz("1.2k"), Some(1200.0));
        assert_eq!(parse_hz("1,2 kHz"), Some(1200.0));
        assert_eq!(parse_hz("fast"), None);
    }

    #[test]
    fn factors_keep_three_digits_and_put_the_middle_by_ratio_in_the_middle() {
        assert_eq!(format_factor(0.707), "0.71");
        assert_eq!(format_factor(4.0), "4.00");
        assert_eq!(format_factor(12.04), "12.0");
        let q = factor_param("Q", 1.0, 0.1..=10.0);
        assert!((q.preview_normalized(1.0) - 0.5).abs() < 1.0e-3);
        assert_eq!(q.string_to_normalized_value("2.5"), Some(q.preview_normalized(2.5)));
        let ratio = factor_param("Ratio", 4.0, 1.0..=20.0).with_unit(":1");
        assert_eq!(ratio.string_to_normalized_value("8:1"), Some(ratio.preview_normalized(8.0)));
    }

    #[test]
    fn times_switch_to_seconds() {
        assert_eq!(format_ms(0.5), "0.50 ms");
        assert_eq!(format_ms(12.0), "12.0 ms");
        assert_eq!(format_ms(250.0), "250 ms");
        assert_eq!(format_ms(1200.0), "1.20 s");
        assert_eq!(parse_ms("250"), Some(250.0));
        assert_eq!(parse_ms("250 ms"), Some(250.0));
        assert_eq!(parse_ms("1.2 s"), Some(1200.0));
        assert_eq!(parse_ms("1.2 km"), None);
    }

    #[test]
    fn pan_reads_left_centre_right() {
        assert_eq!(format_pan(-1.0), "100L");
        assert_eq!(format_pan(0.0), "C");
        assert_eq!(format_pan(0.004), "C");
        assert_eq!(format_pan(0.3), "30R");
        assert_eq!(parse_pan("30L"), Some(-0.3));
        assert_eq!(parse_pan("30 r"), Some(0.3));
        assert_eq!(parse_pan("C"), Some(0.0));
        assert_eq!(parse_pan("-50"), Some(-0.5));
    }

    #[test]
    fn what_a_parameter_shows_can_be_typed_back_in() {
        let params: [(FloatParam, f32); 6] = [
            (db_param("Gain", 0.0, -30.0..=30.0), 0.3),
            (freq_param("Cutoff", 1000.0, 20.0..=20_000.0), 0.8),
            (time_param("Attack", 10.0, 0.1..=500.0), 0.2),
            (time_param("Delay", 250.0, 0.0..=2000.0), 0.9),
            (percent_param("Mix", 0.5), 0.25),
            (pan_param("Pan"), 0.1),
        ];
        for (param, normalized) in params {
            let shown = param.normalized_value_to_string(normalized, true);
            let read = param.string_to_normalized_value(&shown);
            let read = read.unwrap_or_else(|| panic!("{}: cannot read {shown:?}", param.name()));
            // Text is rounded, so allow for that.
            assert!((read - normalized).abs() < 0.01, "{}: {shown:?} read as {read}", param.name());
        }
    }

    #[test]
    fn frequency_and_time_knobs_have_the_geometric_mean_in_the_middle() {
        let cutoff = freq_param("Cutoff", 1000.0, 20.0..=20_000.0);
        let middle = cutoff.preview_plain(0.5);
        assert!((middle - 632.5).abs() < 1.0, "middle of the knob: {middle} Hz");
        // Every octave gets a useful share of the travel, the lowest included.
        assert!(cutoff.preview_normalized(40.0) > 0.1);
        assert!(cutoff.preview_normalized(10_000.0) < 0.9);

        let delay = time_param("Delay", 250.0, 0.0..=2000.0);
        assert!(delay.preview_plain(0.5) < 300.0, "a range from zero still favours short times");
    }

    #[test]
    fn decibel_parameters_move_in_tenths() {
        let gain = db_param("Gain", 0.0, -30.0..=30.0);
        let plain = gain.preview_plain(0.5012);
        assert!((plain * 10.0 - (plain * 10.0).round()).abs() < 1e-3, "snapped: {plain}");
        assert_eq!(gain.normalized_value_to_string(0.5, true), "0.0 dB");
        assert_eq!(gain.normalized_value_to_string(0.75, true), "+15.0 dB");
    }

    #[test]
    fn note_lengths_have_musical_names_and_values() {
        let time = note_length_param("Time", NoteLength::EighthDotted);
        assert_eq!(time.to_string(), "1/8 D");
        assert_eq!(time.step_count(), Some(12), "thirteen lengths");
        assert_eq!(time.value().note_value().beats(), 0.75);
        assert_eq!(NoteLength::Whole.note_value().beats(), 4.0);
        assert!((NoteLength::SixteenthTriplet.note_value().beats() - 1.0 / 6.0).abs() < 1e-12);
        // From long to short, so a knob turned up makes things faster.
        let beats: Vec<f64> =
            (0..13).map(|index| NoteLength::from_index(index).note_value().beats()).collect();
        assert!(beats.windows(2).all(|pair| pair[0] > pair[1]), "{beats:?}");
    }

    #[test]
    fn bipolar_and_whole_number_parameters() {
        let width = bipolar_param("Width", 0.0);
        assert_eq!(width.normalized_value_to_string(0.5, true), "0 %");
        assert_eq!(width.normalized_value_to_string(0.75, true), "+50 %");
        assert_eq!(width.normalized_value_to_string(0.0, true), "-100 %");

        let voices = int_param("Voices", 8, 1..=16);
        assert_eq!(voices.step_count(), Some(15));
        assert!(bypass_param().flags().contains(nice_plug::prelude::ParamFlags::BYPASS));
    }
}
