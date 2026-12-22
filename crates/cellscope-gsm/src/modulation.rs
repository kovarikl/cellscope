//! Spectral properties of a GMSK carrier, for recognising carriers in a power
//! spectrum.
//!
//! The specification defines the modulation, not these figures. They follow
//! from it by computation: GMSK with modulating index 1/2 and BT = 0.3 at
//! 1625/6 ksymb/s (TS 45.004 V19.0.0 §2.1, §2.4 to §2.6) and random data.
//! `scripts/derive-gmsk-spectrum.py` reproduces them (vector set GSM-GMSK-1 in
//! `docs/testing/validation.md`). Transmitter imperfections add to the leakage;
//! TS 45.005 §4.2.1 limits them.

/// Bandwidth, centred on a carrier, in which its power is measured.
///
/// Our choice, not a requirement. A wider one catches more of the carrier but
/// far more of its neighbours: 200 kHz would gain 1.0 dB of power and cost
/// 10 dB of adjacent channel leakage.
pub const MEASUREMENT_BANDWIDTH_HZ: u32 = 120_000;

/// Share of a carrier's power inside [`MEASUREMENT_BANDWIDTH_HZ`] (-1.14 dB).
pub const MEASURED_SHARE: f64 = 0.769;

/// Power that a carrier leaks into the measurement bandwidth of a neighbour
/// 200 kHz away, relative to its power in its own (-27.3 dB).
///
/// A carrier 3.4 kHz off its nominal frequency leaks 1.1 dB more on one side.
/// The channel after next receives less than -68 dB.
pub const ADJACENT_CHANNEL_LEAKAGE: f64 = 1.84e-3;

/// Width of the window around a channel boundary (100 kHz from the carrier)
/// that [`BOUNDARY_DENSITY`] refers to.
pub const BOUNDARY_WINDOW_HZ: u32 = 45_000;

/// Mean power density around a carrier's channel boundary relative to the
/// mean density in its measurement bandwidth (-7.3 dB). A signal wider than a
/// channel has a ratio near 1.
pub const BOUNDARY_DENSITY: f64 = 0.186;
