//! RTL-SDR backend: [`RtlSdrSource`] implements
//! [`IqSource`](cellscope_sdr::IqSource) on the pure-Rust `rtl-sdr-rs` driver
//! (ADR 0009). No driver type appears in this crate's API.
//!
//! Developed for the RTL-SDR Blog V4. What has been observed on hardware is
//! recorded in `docs/development/hardware.md`; other RTL2832U receivers with
//! an R820T or R828D tuner may work but are untested.

mod queue;
mod source;

pub use source::{DeviceInfo, RtlSdrSource, devices};
