//! Recordings as an [`IqSource`].

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use cellscope_core::{Frequency, FrequencyRange};
use sha2::{Digest, Sha512};

use super::metadata::{EXTENSION_NAME, Global, Metadata};
use super::{SigMfError, at, file_pair, hex};
use crate::capabilities::{GainCapabilities, SampleFormat, SourceCapabilities, TuningCapabilities};
use crate::config::{AppliedConfig, GainSetting, StreamConfig};
use crate::error::SourceError;
use crate::lifecycle::Lifecycle;
use crate::sample::{Sample, decode_cf32_le, decode_cu8};
use crate::source::{Discontinuity, IqSource, ReadInfo};

/// Plays a `SigMF` recording.
///
/// The tunable frequencies are the centre frequencies in the recording.
/// Tuning to one plays all its segments in order, with a
/// [`Discontinuity`] wherever the metadata does not show that two segments
/// are contiguous. A recording without a centre frequency tunes to 0 Hz only.
///
/// Reading is limited by the disk, not paced to real time, and ignores the
/// timeout: file reads cannot be interrupted, and complete promptly on local
/// storage.
#[derive(Debug)]
pub struct SigMfSource {
    metadata: Metadata,
    data_path: PathBuf,
    data: File,
    format: SampleFormat,
    sample_rate_hz: f64,
    segments: Vec<Segment>,
    capabilities: SourceCapabilities,
    lifecycle: Lifecycle,
    runs: Vec<Run>,
    current: usize,
    /// Samples already delivered from the current run.
    consumed: u64,
    position: u64,
    bytes: Vec<u8>,
}

/// A capture segment resolved against the data file.
#[derive(Debug, Clone, Copy)]
struct Segment {
    start: u64,
    length: u64,
    global_index: Option<u64>,
    frequency: Frequency,
    gain: Option<GainSetting>,
    ppm: i32,
}

/// Contiguous samples to play, and the gap before them.
#[derive(Debug, Clone, Copy)]
struct Run {
    start: u64,
    length: u64,
    gap: Option<Discontinuity>,
}

impl SigMfSource {
    /// Opens a recording by its metadata file, data file or base name.
    ///
    /// Does not verify `core:sha512`, which would read the whole file; see
    /// [`Self::verify_checksum`]. An incomplete last sample, as left by an
    /// interrupted recorder, is ignored.
    ///
    /// # Errors
    ///
    /// Any [`SigMfError`] except `ChecksumMismatch`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SigMfError> {
        let (meta_path, data_path) = file_pair(path.as_ref());
        let json = std::fs::read(&meta_path).map_err(at(&meta_path))?;
        let metadata: Metadata =
            serde_json::from_slice(&json).map_err(|e| SigMfError::Json(meta_path, e))?;
        let format = supported_format(&metadata.global)?;
        let (sample_rate_hz, nominal_rate) = sample_rate(&metadata.global)?;

        let data = File::open(&data_path).map_err(at(&data_path))?;
        let data_bytes = data.metadata().map_err(at(&data_path))?.len();
        let segments = segments(&metadata, data_bytes / format.bytes_per_sample() as u64)?;
        let tuning = segments
            .iter()
            .filter_map(|s| FrequencyRange::new(s.frequency, s.frequency).ok())
            .collect();

        Ok(Self {
            capabilities: SourceCapabilities {
                tuning: TuningCapabilities::new(tuning),
                sample_rates_hz: vec![nominal_rate..=nominal_rate],
                gain: GainCapabilities::default(),
                native_format: format,
                correction_ppm: None,
            },
            metadata,
            data_path,
            data,
            format,
            sample_rate_hz,
            segments,
            lifecycle: Lifecycle::default(),
            runs: Vec::new(),
            current: 0,
            consumed: 0,
            position: 0,
            bytes: Vec::new(),
        })
    }

    /// The recording's metadata.
    #[must_use]
    pub const fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    /// A configuration that plays the recording from its first segment.
    #[must_use]
    pub fn default_config(&self) -> StreamConfig {
        let frequency = self
            .segments
            .first()
            .map_or(Frequency::from_hz(0), |s| s.frequency);
        let rate = self
            .capabilities
            .sample_rates_hz
            .first()
            .map_or(0, |r| *r.start());
        StreamConfig::new(frequency, rate)
    }

    /// The centre frequencies in the recording, each once.
    #[must_use]
    pub fn center_frequencies(&self) -> Vec<Frequency> {
        let mut centers: Vec<_> = self.segments.iter().map(|s| s.frequency).collect();
        centers.sort_unstable();
        centers.dedup();
        centers
    }

    pub(super) fn ensure_stopped(&self) -> Result<(), SourceError> {
        self.lifecycle.ensure_stopped()
    }

    /// Hashes the data file and compares it with `core:sha512`. Returns
    /// whether the recording has a checksum.
    ///
    /// # Errors
    ///
    /// [`SigMfError::ChecksumMismatch`], or an I/O error.
    pub fn verify_checksum(&self) -> Result<bool, SigMfError> {
        let Some(expected) = &self.metadata.global.sha512 else {
            return Ok(false);
        };
        let mut file = File::open(&self.data_path).map_err(at(&self.data_path))?;
        let mut hasher = Sha512::new();
        let mut chunk = vec![0; 1 << 20];
        loop {
            match file.read(&mut chunk).map_err(at(&self.data_path))? {
                0 => break,
                n => hasher.update(&chunk[..n]),
            }
        }
        if hex(&hasher.finalize()).eq_ignore_ascii_case(expected) {
            Ok(true)
        } else {
            Err(SigMfError::ChecksumMismatch)
        }
    }

    fn seek_to_run(&mut self) -> io::Result<()> {
        if let Some(run) = self.runs.get(self.current) {
            let offset = run.start * self.format.bytes_per_sample() as u64;
            self.data.seek(SeekFrom::Start(offset))?;
        }
        Ok(())
    }
}

impl IqSource for SigMfSource {
    fn capabilities(&self) -> &SourceCapabilities {
        &self.capabilities
    }

    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        self.lifecycle.ensure_stopped()?;
        self.capabilities.check(config)?;
        let center = config.center_frequency;
        self.runs = runs(self.segments.iter().filter(|s| s.frequency == center));
        // The settings the recording was made with, from the first segment.
        let first = self.segments.iter().find(|s| s.frequency == center);
        let applied = AppliedConfig {
            center_frequency: center,
            sample_rate_hz: self.sample_rate_hz,
            gain: first.and_then(|s| s.gain),
            correction_ppm: first.map_or(0, |s| s.ppm),
        };
        self.lifecycle.configured(applied.clone());
        Ok(applied)
    }

    fn start(&mut self) -> Result<(), SourceError> {
        self.lifecycle.start()?;
        self.current = 0;
        self.consumed = 0;
        self.position = 0;
        self.seek_to_run()
            .inspect_err(|_| self.lifecycle.stop())
            .map_err(SourceError::Io)
    }

    fn read(&mut self, buf: &mut [Sample], _timeout: Duration) -> Result<ReadInfo, SourceError> {
        self.lifecycle.ensure_running()?;
        let mut info = ReadInfo {
            samples: 0,
            first_sample: self.position,
            discontinuity: None,
        };
        if buf.is_empty() {
            return Ok(info);
        }
        if self
            .runs
            .get(self.current)
            .is_some_and(|run| self.consumed == run.length)
        {
            self.current += 1;
            self.consumed = 0;
            self.seek_to_run()?;
        }
        let Some(run) = self.runs.get(self.current) else {
            return Err(SourceError::EndOfStream);
        };
        if self.consumed == 0 {
            info.discontinuity = run.gap;
            info.first_sample += run.gap.and_then(|gap| gap.lost_samples).unwrap_or(0);
        }
        let left = run.length - self.consumed;
        info.samples = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));

        self.bytes
            .resize(info.samples * self.format.bytes_per_sample(), 0);
        self.data.read_exact(&mut self.bytes)?;
        match self.format {
            SampleFormat::Cu8 => decode_cu8(&self.bytes, buf),
            SampleFormat::Cf32Le => decode_cf32_le(&self.bytes, buf),
        };
        self.consumed += info.samples as u64;
        self.position = info.end_sample();
        Ok(info)
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.lifecycle.stop();
        Ok(())
    }
}

/// The sample format, after rejecting everything that would make the plain
/// interpretation of the data file wrong.
fn supported_format(global: &Global) -> Result<SampleFormat, SigMfError> {
    let unsupported = |what: String| Err(SigMfError::Unsupported(what));
    if !global.version.starts_with("1.") {
        return unsupported(format!("core:version {:?}", global.version));
    }
    if global.num_channels.is_some_and(|n| n != 1) {
        return unsupported("more than one channel".to_owned());
    }
    if global.trailing_bytes.is_some_and(|n| n != 0) {
        return unsupported("core:trailing_bytes".to_owned());
    }
    if global.dataset.is_some() {
        return unsupported("core:dataset".to_owned());
    }
    if global.metadata_only == Some(true) {
        return unsupported("core:metadata_only".to_owned());
    }
    if let Some(e) = global
        .extensions
        .iter()
        .find(|e| !e.optional && e.name != EXTENSION_NAME)
    {
        return unsupported(format!("mandatory extension {:?}", e.name));
    }
    SampleFormat::from_sigmf_datatype(&global.datatype)
        .ok_or_else(|| SigMfError::Unsupported(format!("core:datatype {:?}", global.datatype)))
}

/// The exact sample rate and its nearest integer, by which it is selected.
fn sample_rate(global: &Global) -> Result<(f64, u32), SigMfError> {
    let rate = global
        .sample_rate
        .ok_or_else(|| SigMfError::Unsupported("no core:sample_rate".to_owned()))?;
    if !(1.0..=f64::from(u32::MAX)).contains(&rate) {
        return Err(SigMfError::Unsupported(format!("sample rate {rate} Hz")));
    }
    // In range by the check above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let nominal = rate.round() as u32;
    Ok((rate, nominal))
}

/// Resolves the capture segments. Samples before the first one have no
/// description and are not played.
fn segments(metadata: &Metadata, total: u64) -> Result<Vec<Segment>, SigMfError> {
    let mut segments = Vec::with_capacity(metadata.captures.len());
    let mut captures = metadata.captures.iter().peekable();
    if captures.peek().is_none() {
        return Err(SigMfError::Unsupported("no capture segments".to_owned()));
    }
    while let Some(capture) = captures.next() {
        let start = capture.sample_start;
        let end = captures.peek().map_or(total, |next| next.sample_start);
        if start > end || end > total {
            return Err(SigMfError::Invalid(format!(
                "capture at sample {start} is out of order or beyond the {total} samples of data"
            )));
        }
        if capture.header_bytes.is_some_and(|n| n != 0) {
            return Err(SigMfError::Unsupported("core:header_bytes".to_owned()));
        }
        segments.push(Segment {
            start,
            length: end - start,
            global_index: capture.global_index,
            frequency: frequency(capture.frequency)?,
            gain: capture.gain.map(GainSetting::try_from).transpose()?,
            ppm: capture.ppm.unwrap_or(0),
        });
    }
    let mut stream_end = 0;
    for segment in &segments {
        if let Some(index) = segment.global_index {
            if index < stream_end {
                return Err(SigMfError::Invalid(format!(
                    "core:global_index {index} overlaps the previous segment"
                )));
            }
            stream_end = index.checked_add(segment.length).ok_or_else(|| {
                SigMfError::Invalid(format!("core:global_index {index} is too large"))
            })?;
        }
    }
    Ok(segments)
}

/// Rounds a recorded centre frequency to whole hertz.
fn frequency(hz: Option<f64>) -> Result<Frequency, SigMfError> {
    /// Above any radio frequency, and exactly representable in `f64`.
    const LIMIT_HZ: f64 = 1e15;
    let hz = hz.unwrap_or(0.0);
    if !(0.0..=LIMIT_HZ).contains(&hz) {
        return Err(SigMfError::Invalid(format!("core:frequency is {hz} Hz")));
    }
    // In range by the check above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Ok(Frequency::from_hz(hz.round() as u64))
}

/// Joins contiguous segments and determines the gaps between the others.
fn runs<'a>(segments: impl Iterator<Item = &'a Segment>) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut previous: Option<&Segment> = None;
    for segment in segments.filter(|s| s.length > 0) {
        let gap = previous.map(|p| Discontinuity {
            lost_samples: match (p.global_index, segment.global_index) {
                // Ordered, as checked by `segments`.
                (Some(before), Some(after)) => Some(after - before - p.length),
                _ => None,
            },
        });
        let adjacent = previous.is_some_and(|p| p.start + p.length == segment.start);
        match runs.last_mut() {
            Some(run)
                if adjacent
                    && gap
                        == Some(Discontinuity {
                            lost_samples: Some(0),
                        }) =>
            {
                run.length += segment.length;
            }
            _ => runs.push(Run {
                start: segment.start,
                length: segment.length,
                gap,
            }),
        }
        previous = Some(segment);
    }
    runs
}
