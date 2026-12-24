//! Reading and writing `SigMF` recordings (<https://sigmf.org>), limited to
//! what Cellscope needs (`docs/testing/fixtures.md`).
//!
//! Supported: one channel of `cu8` or `cf32_le` in a `.sigmf-data` file next
//! to its `.sigmf-meta` file, `SigMF` 1.x. A recording that needs anything
//! else (header or trailing bytes, several channels, mandatory extensions,
//! archives) is rejected, never misread.
//!
//! Lost samples are stored the way `SigMF` intends: a new capture segment
//! starts after each gap, and `core:global_index` holds its position in the
//! original sample stream.

mod metadata;
mod reader;
mod record;
mod recordings;
mod writer;

use core::fmt;
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};

pub use metadata::{
    AutoKeyword, Capture, EXTENSION_VERSION, Extension, Global, Metadata, RecordedGain, format_utc,
};
pub use reader::SigMfSource;
pub use record::{RecordError, Recorded, record};
pub use recordings::Recordings;
pub use writer::{Description, SigMfWriter};

/// Why a recording cannot be read or written.
#[derive(Debug)]
#[non_exhaustive]
pub enum SigMfError {
    /// A file operation failed. Writers never overwrite existing files.
    Io(PathBuf, io::Error),
    /// The metadata is not valid `SigMF` JSON.
    Json(PathBuf, serde_json::Error),
    /// The metadata contradicts itself or the data file.
    Invalid(String),
    /// The recording uses a `SigMF` feature that Cellscope does not support.
    Unsupported(String),
    /// The data does not match its `core:sha512`.
    ChecksumMismatch,
}

impl fmt::Display for SigMfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(path, e) => write!(f, "{}: {e}", path.display()),
            Self::Json(path, e) => write!(f, "{}: invalid metadata: {e}", path.display()),
            Self::Invalid(what) => write!(f, "invalid recording: {what}"),
            Self::Unsupported(what) => write!(f, "unsupported recording: {what}"),
            Self::ChecksumMismatch => f.write_str("sample data does not match core:sha512"),
        }
    }
}

impl Error for SigMfError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(_, e) => Some(e),
            Self::Json(_, e) => Some(e),
            _ => None,
        }
    }
}

/// Attaches the path to an I/O error.
fn at(path: &Path) -> impl FnOnce(io::Error) -> SigMfError + '_ {
    move |e| SigMfError::Io(path.to_owned(), e)
}

/// The (metadata, data) paths of a recording, given either one or their
/// common base name.
fn file_pair(path: &Path) -> (PathBuf, PathBuf) {
    let is_member = path
        .extension()
        .is_some_and(|e| e == "sigmf-meta" || e == "sigmf-data");
    if is_member {
        return (
            path.with_extension("sigmf-meta"),
            path.with_extension("sigmf-data"),
        );
    }
    let with_suffix = |suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    (with_suffix(".sigmf-meta"), with_suffix(".sigmf-data"))
}

/// Lowercase hexadecimal, as used by `core:sha512`.
fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        // Writing to a String cannot fail.
        let _ = write!(out, "{b:02x}");
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_member_or_the_base_name_finds_both_files() {
        let expected = (
            PathBuf::from("dir/rec.1.sigmf-meta"),
            PathBuf::from("dir/rec.1.sigmf-data"),
        );
        for name in ["dir/rec.1", "dir/rec.1.sigmf-meta", "dir/rec.1.sigmf-data"] {
            assert_eq!(file_pair(Path::new(name)), expected, "{name}");
        }
    }
}
