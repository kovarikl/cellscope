//! Hardware-independent description of IQ sample sources.
//!
//! This crate defines what any IQ source (an SDR device, a recording, a
//! synthetic generator) can do, so that the scanner can plan a scan from
//! declared capabilities instead of assuming every receiver is the same.
//! It contains no device drivers and no FFI; backends such as
//! `cellscope-rtlsdr` (M1) implement its interfaces in their own crates.
//!
//! Contents today:
//!
//! - [`capabilities`]: [`SampleFormat`] and [`TuningCapabilities`].
//!
//! Planned for M1 (design in `docs/adr/0002-sdr-hardware-abstraction.md`):
//! the `IqSource` trait (configure, start, read into caller-owned buffers,
//! stop), device enumeration, gain and sample-rate capabilities, recorded
//! (SigMF) and synthetic sources.

pub mod capabilities;

pub use capabilities::{SampleFormat, TuningCapabilities};
