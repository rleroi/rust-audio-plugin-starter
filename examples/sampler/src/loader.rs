//! Reading audio files. Slow work: never call any of this on the audio thread.

use crate::dsp::{Sample, built_in_sample};
use dsp_kit::handoff::Sender;
use dsp_kit::sample::SampleBuffer;
use std::fs::File;
use std::path::Path;
use std::sync::{Arc, Mutex};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// The file types the "open" dialog offers. What can really be read is decided by the
/// features of the `symphonia` crate in the workspace's `Cargo.toml`.
pub const EXTENSIONS: &[&str] = &["wav", "aif", "aiff", "flac", "mp3", "ogg"];

/// The longest recording that is loaded, in seconds. A sampler keeps the whole recording in
/// memory, so an hour-long file dropped in by accident should not take a gigabyte.
pub const LONGEST_SECONDS: usize = 300;

/// Read a whole audio file into memory. Channels beyond the second are left out.
pub fn read_file(path: &Path) -> Result<SampleBuffer, String> {
    let problem = |what: &str, error: &dyn std::fmt::Display| format!("{what}: {error}");

    let file = File::open(path).map_err(|error| problem("Cannot open the file", &error))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
        .map_err(|error| problem("Not an audio file this plugin can read", &error))?;

    let track = format.default_track(TrackType::Audio).ok_or("The file has no audio in it")?;
    let track_id = track.id;
    let codec = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or("The file has no audio in it")?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(codec, &AudioDecoderOptions::default())
        .map_err(|error| problem("Cannot decode this kind of audio", &error))?;

    let mut channels: Vec<Vec<f32>> = Vec::new();
    let mut sample_rate = 0;
    // One packet of the file at a time, as left, right, left, right...
    let mut interleaved: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // Files that were cut off still give what they have.
            Err(_) if !channels.is_empty() => break,
            Err(error) => return Err(problem("Cannot read the file", &error)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // A damaged stretch: skip it and go on.
            Err(Error::DecodeError(_)) => continue,
            Err(error) => return Err(problem("Cannot decode the file", &error)),
        };

        let num_channels = decoded.spec().channels().count().max(1);
        sample_rate = decoded.spec().rate();
        if channels.is_empty() {
            channels = vec![Vec::new(); num_channels.min(2)];
        }
        decoded.copy_to_vec_interleaved(&mut interleaved);
        for frame in interleaved.chunks_exact(num_channels) {
            for (channel, sample) in channels.iter_mut().zip(frame) {
                channel.push(*sample);
            }
        }
        if channels[0].len() >= LONGEST_SECONDS * sample_rate as usize {
            break;
        }
    }

    if channels.first().is_none_or(Vec::is_empty) || sample_rate == 0 {
        return Err("The file has no audio in it".to_owned());
    }
    Ok(SampleBuffer::new(channels, sample_rate as f32))
}

/// What the plugin has loaded: shared between the plugin, its window and the background
/// thread that reads files. The audio thread never comes here; it gets its recordings
/// through the `handoff`.
#[derive(Debug)]
pub struct Library {
    to_audio_thread: Sender<Sample>,
    loaded: Mutex<Loaded>,
}

/// The recording that is in use, as the window shows it.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The file it came from. Empty for the built-in sound.
    pub path: String,
    /// What to call it on screen.
    pub name: String,
    pub sample: Sample,
    /// Why the last attempt to load a file failed, if it did.
    pub problem: Option<String>,
}

impl Library {
    /// A library that starts with the built-in sound, as the DSP does.
    pub fn new(to_audio_thread: Sender<Sample>) -> Self {
        Self { to_audio_thread, loaded: Mutex::new(Self::built_in()) }
    }

    fn built_in() -> Loaded {
        Loaded {
            path: String::new(),
            name: "Built-in pluck".to_owned(),
            sample: Arc::new(built_in_sample()),
            problem: None,
        }
    }

    /// Look at what is loaded.
    pub fn look<R>(&self, look: impl FnOnce(&Loaded) -> R) -> Option<R> {
        self.loaded.lock().ok().map(|loaded| look(&loaded))
    }

    /// Read the file at `path` and make it the sound of the plugin. Returns whether that
    /// worked; if not, the old sound stays and [`Loaded::problem`] says why.
    pub fn load(&self, path: &Path) -> bool {
        // The slow part comes first, without holding the lock.
        let result = read_file(path);
        let Ok(mut loaded) = self.loaded.lock() else { return false };
        match result {
            Ok(sample) => {
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
                *loaded = Loaded {
                    path: path.to_string_lossy().into_owned(),
                    name: name.unwrap_or_default(),
                    sample: Arc::new(sample),
                    problem: None,
                };
                self.to_audio_thread.send(loaded.sample.clone());
                true
            }
            Err(problem) => {
                loaded.problem = Some(problem);
                false
            }
        }
    }

    /// Make sure the sound is the one a saved project asks for: the file at `path`, or the
    /// built-in sound if `path` is empty. Does nothing if that is loaded already.
    pub fn restore(&self, path: &str) {
        let current = self.look(|loaded| loaded.path.clone()).unwrap_or_default();
        if path == current {
            return;
        }
        if !path.is_empty() {
            self.load(Path::new(path));
        } else if let Ok(mut loaded) = self.loaded.lock() {
            *loaded = Self::built_in();
            self.to_audio_thread.send(loaded.sample.clone());
        }
    }

    /// Free the recordings the audio thread has stopped using.
    pub fn tidy(&self) {
        self.to_audio_thread.tidy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A file in the system's temporary folder that is removed again at the end of the test.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            Self(std::env::temp_dir().join(format!("sampler-{}-{name}", std::process::id())))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn a_wav_file_comes_back_as_it_was_written() -> Result<(), String> {
        let scratch = Scratch::new("stereo.wav");
        let left: Vec<f32> = (0..4_410).map(|index| (index as f32 * 0.05).sin() * 0.5).collect();
        let right: Vec<f32> = left.iter().map(|sample| -sample).collect();
        test_kit::golden::write_wav(&scratch.0, &[left.clone(), right], 44_100.0)?;

        let sample = read_file(&scratch.0)?;
        assert_eq!((sample.num_channels(), sample.len()), (2, 4_410));
        assert_eq!(sample.sample_rate(), 44_100.0);
        let worst = left
            .iter()
            .zip(sample.channel(0))
            .map(|(written, read)| (written - read).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1.0e-4, "off by {worst}");
        assert!((sample.channel(1)[100] + left[100]).abs() < 1.0e-4, "the right channel too");
        Ok(())
    }

    #[test]
    fn the_library_hands_a_loaded_file_to_the_audio_thread() -> Result<(), String> {
        let scratch = Scratch::new("library.wav");
        test_kit::golden::write_wav(&scratch.0, &[vec![0.25; 1_000]], 48_000.0)?;
        let (sender, mut receiver) = dsp_kit::handoff::handoff();
        let library = Library::new(sender);
        assert_eq!(library.look(|loaded| loaded.name.clone()).as_deref(), Some("Built-in pluck"));

        assert!(library.load(&scratch.0));
        assert!(receiver.update());
        assert_eq!(receiver.get().map(|sample| sample.len()), Some(1_000));
        let name = library.look(|loaded| loaded.name.clone()).unwrap_or_default();
        assert!(name.ends_with("library.wav"), "{name}");

        // A file that cannot be read leaves the sound alone and says why.
        assert!(!library.load(Path::new("/no/such/file.wav")));
        assert!(!receiver.update());
        assert_eq!(library.look(|loaded| loaded.problem.is_some()), Some(true));
        assert_eq!(library.look(|loaded| loaded.sample.len()), Some(1_000));

        // A project that was saved with the built-in sound gets it back.
        let path = scratch.0.to_string_lossy().into_owned();
        library.restore(&path);
        assert!(!receiver.update(), "already loaded: nothing to do");
        library.restore("");
        assert!(receiver.update());
        assert_eq!(library.look(|loaded| loaded.path.is_empty()), Some(true));
        library.tidy();
        Ok(())
    }

    #[test]
    fn what_is_not_audio_is_refused_with_a_reason() {
        let scratch = Scratch::new("notes.wav");
        assert!(std::fs::write(&scratch.0, "this is not a recording").is_ok());
        let refused = read_file(&scratch.0);
        assert!(refused.is_err_and(|reason| reason.starts_with("Not an audio file")));

        let missing = read_file(Path::new("/no/such/folder/sound.wav"));
        assert!(missing.is_err_and(|reason| reason.starts_with("Cannot open the file")));
    }
}
