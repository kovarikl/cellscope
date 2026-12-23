//! Physical layer of the broadcast carrier: from wideband samples to bits.
//!
//! 1. [`ChannelSelector`] turns a capture into the baseband of one carrier.
//! 2. [`fcch::detect`] finds frequency correction bursts, which give the
//!    frequency offset and rough timing.
//! 3. [`sch::receive`] finds the synchronisation burst that follows one TDMA
//!    frame later and demodulates it.
//!
//! [`crate::sync::synchronise`] runs steps 2 and 3 and decodes the result.
//! [`crate::bcch::receive`] then demodulates the normal bursts of the BCCH.
//!
//! "Baseband" always means samples of one carrier, centred on 0 Hz, at
//! [`BASEBAND_RATE_HZ`]: four samples per symbol. Positions are indices into
//! such a buffer.

pub mod burst;
mod channel;
mod equaliser;
pub mod fcch;
pub(crate) mod normal;
pub mod sch;

pub use channel::ChannelSelector;

/// Modulating symbol rate, 1625/6 kHz (TS 45.004 V19.0.0 §2.1).
pub const SYMBOL_RATE_HZ: f64 = 1_625_000.0 / 6.0;

/// Baseband samples per symbol.
pub const SAMPLES_PER_SYMBOL: usize = 4;

/// Sample rate of the baseband, 1.0833 MHz (ADR 0010).
pub const BASEBAND_RATE_HZ: f64 = SYMBOL_RATE_HZ * 4.0;

/// Converts a small count or index to `f64`. Exact below 2^53.
#[allow(clippy::cast_precision_loss)]
const fn real(n: usize) -> f64 {
    n as f64
}
