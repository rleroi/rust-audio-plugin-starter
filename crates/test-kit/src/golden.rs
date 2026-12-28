//! Audio snapshot tests ("golden files").
//!
//! Render something, save it as a WAV file next to your tests, and from then on every test run
//! compares against that file. If the sound changes - on purpose or by accident - the test
//! fails and you can listen to both versions.
//!
//! Files live in `tests/golden/` of the crate under test:
//!
//! - `<name>.wav` - the accepted sound. Commit it.
//! - `<name>.actual.wav` - written when a comparison fails. Git ignores it.
//!
//! To accept the current sound as the new truth, run `cargo xtask golden --update` (or set the
//! `UPDATE_GOLDEN=1` environment variable for a single `cargo test`).

use crate::measure::max_difference;
use std::path::{Path, PathBuf};

/// How far a sample may be off before the comparison fails: -80 dB, well below audible.
///
/// Not zero, because math functions like `sin` and `tanh` differ in the last digits between
/// operating systems.
pub const DEFAULT_TOLERANCE: f32 = 1.0e-4;

/// Compare `audio` against `tests/golden/<name>.wav`, allowing [`DEFAULT_TOLERANCE`].
///
/// Panics with instructions when the file is missing or the audio differs.
pub fn assert_matches_golden(name: &str, audio: &[Vec<f32>], sample_rate: f32) {
    assert_matches_golden_within(name, audio, sample_rate, DEFAULT_TOLERANCE);
}

/// Like [`assert_matches_golden`] with your own tolerance per sample.
pub fn assert_matches_golden_within(
    name: &str,
    audio: &[Vec<f32>],
    sample_rate: f32,
    tolerance: f32,
) {
    let directory = golden_directory();
    let golden_path = directory.join(format!("{name}.wav"));
    let actual_path = directory.join(format!("{name}.actual.wav"));

    if update_requested() {
        write_wav(&golden_path, audio, sample_rate)
            .unwrap_or_else(|error| panic!("could not write {}: {error}", golden_path.display()));
        let _ = std::fs::remove_file(&actual_path);
        println!("golden file updated: {}", golden_path.display());
        return;
    }

    if !golden_path.exists() {
        panic!(
            "there is no golden file for \"{name}\" yet ({}).\n\
             Listen to what your plugin does, and when you are happy with it, create the file \
             with:\n\n    cargo xtask golden --update\n",
            golden_path.display()
        );
    }

    let (golden, golden_rate) = read_wav(&golden_path)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", golden_path.display()));

    let problem = if golden_rate != sample_rate {
        Some(format!("the golden file is {golden_rate} Hz, the render is {sample_rate} Hz"))
    } else {
        match max_difference(&golden, audio) {
            Err(shape) => Some(format!("different shape: {shape}")),
            Ok(difference) if difference.amount > tolerance => Some(format!(
                "largest difference is {:.6} (allowed: {tolerance}) at sample {} of channel {}",
                difference.amount, difference.frame, difference.channel
            )),
            Ok(_) => None,
        }
    };

    match problem {
        None => {
            let _ = std::fs::remove_file(&actual_path);
        }
        Some(problem) => {
            let saved = match write_wav(&actual_path, audio, sample_rate) {
                Ok(()) => format!("The new sound was saved as {}", actual_path.display()),
                Err(error) => format!("(could not save the new sound: {error})"),
            };
            panic!(
                "the sound of \"{name}\" changed: {problem}.\n{saved}\n\
                 Listen to both files. If the change is what you wanted, accept it with:\n\n    \
                 cargo xtask golden --update\n"
            );
        }
    }
}

fn update_requested() -> bool {
    std::env::var("UPDATE_GOLDEN").is_ok_and(|value| !value.is_empty() && value != "0")
}

fn golden_directory() -> PathBuf {
    // Cargo sets this to the directory of the crate whose tests are running.
    let crate_directory = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    crate_directory.join("tests").join("golden")
}

/// Save audio as a 32-bit float WAV file. Creates the directory if needed.
pub fn write_wav(path: &Path, audio: &[Vec<f32>], sample_rate: f32) -> Result<(), String> {
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    }
    let spec = hound::WavSpec {
        channels: audio.len() as u16,
        sample_rate: sample_rate as u32,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(|error| error.to_string())?;
    let num_frames = audio.first().map_or(0, Vec::len);
    for frame in 0..num_frames {
        for channel in audio {
            let sample = channel.get(frame).copied().unwrap_or(0.0);
            writer.write_sample(sample).map_err(|error| error.to_string())?;
        }
    }
    writer.finalize().map_err(|error| error.to_string())
}

/// Load a WAV file as `(channels, sample_rate)`. Integer formats are converted to `-1.0..=1.0`.
pub fn read_wav(path: &Path) -> Result<(Vec<Vec<f32>>, f32), String> {
    let mut reader = hound::WavReader::open(path).map_err(|error| error.to_string())?;
    let spec = reader.spec();
    let num_channels = usize::from(spec.channels).max(1);

    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => {
            reader.samples::<f32>().collect::<Result<_, _>>().map_err(|error| error.to_string())?
        }
        hound::SampleFormat::Int => {
            let full_scale = (1_i64 << (spec.bits_per_sample.max(1) - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|sample| sample.map(|value| value as f32 / full_scale))
                .collect::<Result<_, _>>()
                .map_err(|error| error.to_string())?
        }
    };

    let mut channels = vec![Vec::with_capacity(interleaved.len() / num_channels); num_channels];
    for frame in interleaved.chunks_exact(num_channels) {
        for (channel, sample) in channels.iter_mut().zip(frame) {
            channel.push(*sample);
        }
    }
    Ok((channels, spec.sample_rate as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip_is_exact() {
        let directory = std::env::temp_dir().join(format!("test-kit-wav-{}", std::process::id()));
        let path = directory.join("round_trip.wav");
        let audio = vec![vec![0.0, 0.25, -0.5, 1.0], vec![0.125, -1.0, 0.0, 0.3333]];

        write_wav(&path, &audio, 44_100.0).unwrap();
        let (loaded, sample_rate) = read_wav(&path).unwrap();
        let _ = std::fs::remove_dir_all(&directory);

        assert_eq!(loaded, audio);
        assert_eq!(sample_rate, 44_100.0);
    }
}
