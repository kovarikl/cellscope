//! Hardware-independent IQ sample sources.
//!
//! This crate defines what any IQ source (an SDR device, a recording, a
//! synthetic generator) can do and how samples are read from it, so that the
//! scanner can plan from declared capabilities and run without hardware. It
//! contains no device drivers and no FFI; backends such as
//! `cellscope-rtlsdr` implement [`IqSource`] in their own crates.
//!
//! - [`source`]: the [`IqSource`] trait and per-read metadata.
//! - [`capabilities`], [`config`], [`error`]: what a source supports, what was
//!   requested and applied, and what can go wrong.
//! - [`sample`]: the [`Sample`] type and wire format conversion.
//! - [`synthetic`]: tones and noise ([`SyntheticSource`]).
//! - [`sigmf`]: reading and writing `SigMF` recordings.
//! - [`testing`]: the conformance suite and a scripted mock.
//!
//! Design: `docs/adr/0002-sdr-hardware-abstraction.md`.

// Discrete sample rates are one-point ranges, so one-range lists are normal.
#![allow(clippy::single_range_in_vec_init)]

pub mod capabilities;
pub mod config;
pub mod error;
mod lifecycle;
pub mod sample;
pub mod sigmf;
pub mod source;
pub mod synthetic;
pub mod testing;

pub use capabilities::{
    Gain, GainCapabilities, SampleFormat, SourceCapabilities, TuningCapabilities,
};
pub use config::{AppliedConfig, GainSetting, StreamConfig};
pub use error::{ConfigError, SourceError};
pub use sample::Sample;
pub use source::{Discontinuity, IqSource, READ_OVERHEAD, ReadInfo};
pub use synthetic::SyntheticSource;
