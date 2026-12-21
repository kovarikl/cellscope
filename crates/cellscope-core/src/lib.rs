//! Shared domain vocabulary for Cellscope.
//!
//! This crate owns small, stable value types that more than one other crate
//! needs. It has no third-party dependencies, no I/O and no knowledge of GSM,
//! SDR hardware or any frontend.
//!
//! Contents today:
//!
//! - [`frequency`]: [`Frequency`] (integer hertz) and [`FrequencyRange`].
//!
//! Planned (see `docs/architecture/overview.md`): signal measurement units
//! (M2), sample-clock timestamps (M1), and the cell observation record (M5).
//! A type belongs here only if at least two crates need it; anything specific
//! to GSM lives in `cellscope-gsm`, anything specific to IQ sources lives in
//! `cellscope-sdr`.

pub mod frequency;

pub use frequency::{Frequency, FrequencyRange, InvertedRangeError};
