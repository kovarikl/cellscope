//! Recording a stream to `SigMF`.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;
use sha2::{Digest, Sha512};

use super::metadata::{
    Capture, EXTENSION_NAME, EXTENSION_VERSION, Extension, Global, Metadata, RecordedGain,
    SIGMF_VERSION, format_utc,
};
use super::{SigMfError, at, file_pair, hex};
use crate::capabilities::SampleFormat;
use crate::config::AppliedConfig;
use crate::sample::{Sample, to_cu8};
use crate::source::ReadInfo;

/// Descriptive metadata supplied by whoever makes a recording.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Description {
    /// Receiver hardware (`core:hw`).
    pub hw: Option<String>,
    /// Free text (`core:description`).
    pub description: Option<String>,
    /// Author (`core:author`).
    pub author: Option<String>,
    /// License URL (`core:license`).
    pub license: Option<String>,
    /// Origin and conditions (`cellscope:provenance`).
    pub provenance: Option<String>,
    /// Expected observations (`cellscope:expected`).
    pub expected: Option<Value>,
}

/// Writes one stream to a new recording.
///
/// The metadata file is written by [`Self::finish`]; without it the data file
/// is left behind and is not a recording. Existing files are never
/// overwritten.
#[derive(Debug)]
pub struct SigMfWriter {
    meta_path: PathBuf,
    data_path: PathBuf,
    data: BufWriter<File>,
    hasher: Sha512,
    format: SampleFormat,
    metadata: Metadata,
    applied: AppliedConfig,
    start_time: SystemTime,
    /// Samples written so far.
    written: u64,
    /// Whether the stream index still counts every sample since the start,
    /// i.e. no unknown loss has occurred.
    index_known: bool,
    bytes: Vec<u8>,
}

impl SigMfWriter {
    /// Creates `<path>.sigmf-data` for a stream with the configuration
    /// `applied` that starts at `start_time`.
    ///
    /// Use the source's native format to record without loss. `cu8` saturates
    /// at full scale.
    ///
    /// # Errors
    ///
    /// [`SigMfError::Io`], in particular if either file exists.
    pub fn create(
        path: impl AsRef<Path>,
        format: SampleFormat,
        applied: AppliedConfig,
        start_time: SystemTime,
        description: Description,
    ) -> Result<Self, SigMfError> {
        let (meta_path, data_path) = file_pair(path.as_ref());
        if meta_path.try_exists().map_err(at(&meta_path))? {
            return Err(at(&meta_path)(std::io::ErrorKind::AlreadyExists.into()));
        }
        let data = File::create_new(&data_path).map_err(at(&data_path))?;
        let global = Global {
            datatype: format.sigmf_datatype().to_owned(),
            version: SIGMF_VERSION.to_owned(),
            sample_rate: Some(applied.sample_rate_hz),
            recorder: Some(format!("cellscope {}", env!("CARGO_PKG_VERSION"))),
            hw: description.hw,
            description: description.description,
            author: description.author,
            license: description.license,
            provenance: description.provenance,
            expected: description.expected,
            extensions: vec![Extension {
                name: EXTENSION_NAME.to_owned(),
                version: EXTENSION_VERSION.to_owned(),
                optional: true,
            }],
            ..Global::default()
        };
        Ok(Self {
            meta_path,
            data_path,
            data: BufWriter::new(data),
            hasher: Sha512::new(),
            format,
            metadata: Metadata {
                global,
                captures: Vec::new(),
                annotations: Vec::new(),
            },
            applied,
            start_time,
            written: 0,
            index_known: true,
            bytes: Vec::new(),
        })
    }

    /// Appends the samples of one read. `buf` is the buffer passed to
    /// [`crate::IqSource::read`]; only its first `info.samples` are used.
    ///
    /// # Errors
    ///
    /// [`SigMfError::Io`]. The recording is then incomplete.
    pub fn write(&mut self, info: &ReadInfo, buf: &[Sample]) -> Result<(), SigMfError> {
        let samples = &buf[..info.samples.min(buf.len())];
        if samples.is_empty() {
            return Ok(());
        }
        if self.metadata.captures.is_empty() || info.discontinuity.is_some() {
            self.begin_segment(info);
        }
        self.bytes.clear();
        for &sample in samples {
            match self.format {
                SampleFormat::Cu8 => self.bytes.extend(to_cu8(sample)),
                SampleFormat::Cf32Le => {
                    self.bytes.extend(sample.re.to_le_bytes());
                    self.bytes.extend(sample.im.to_le_bytes());
                }
            }
        }
        self.hasher.update(&self.bytes);
        self.data
            .write_all(&self.bytes)
            .map_err(at(&self.data_path))?;
        self.written += samples.len() as u64;
        Ok(())
    }

    fn begin_segment(&mut self, info: &ReadInfo) {
        if info
            .discontinuity
            .is_some_and(|gap| gap.lost_samples.is_none())
        {
            self.index_known = false;
        }
        // Positions and times after an unknown loss would be wrong: omit them.
        let position = self.index_known.then_some(info.first_sample);
        // Sample counts stay far below 2^53, so the conversion is exact.
        #[allow(clippy::cast_precision_loss)]
        let datetime = position
            .map(|n| n as f64 / self.applied.sample_rate_hz)
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
            .and_then(|offset| self.start_time.checked_add(offset))
            .and_then(format_utc);
        // Radio frequencies are far below 2^53 Hz as well.
        #[allow(clippy::cast_precision_loss)]
        let frequency = self.applied.center_frequency.as_hz() as f64;
        self.metadata.captures.push(Capture {
            sample_start: self.written,
            global_index: position,
            frequency: Some(frequency),
            datetime,
            header_bytes: None,
            gain: self.applied.gain.map(RecordedGain::from),
            ppm: Some(self.applied.correction_ppm),
        });
    }

    /// Completes the recording: flushes the data and writes the metadata,
    /// which is also returned.
    ///
    /// # Errors
    ///
    /// [`SigMfError::Io`], or [`SigMfError::Invalid`] if nothing was written. The
    /// empty data file is removed then.
    pub fn finish(mut self) -> Result<Metadata, SigMfError> {
        if self.written == 0 {
            // Created by this writer, and empty. If it stays, it does no harm.
            let _ = std::fs::remove_file(&self.data_path);
            return Err(SigMfError::Invalid("no samples were recorded".to_owned()));
        }
        self.data.flush().map_err(at(&self.data_path))?;
        self.metadata.global.sha512 = Some(hex(&self.hasher.finalize()));
        let mut json = serde_json::to_vec_pretty(&self.metadata)
            .map_err(|e| SigMfError::Json(self.meta_path.clone(), e))?;
        json.push(b'\n');
        File::create_new(&self.meta_path)
            .and_then(|mut file| file.write_all(&json))
            .map_err(at(&self.meta_path))?;
        Ok(self.metadata)
    }
}
