//! GSM-specific functionality for Cellscope, implemented natively from the
//! 3GPP specifications listed in `docs/standards/register.md`.
//!
//! Scope is receive-only and limited to publicly broadcast information
//! (FCCH, SCH, BCCH and the System Information messages carried on it). See
//! `AGENTS.md` in this directory for the module rules.
//!
//! Contents today:
//!
//! - [`band`]: frequency bands and the fixed ARFCN designation of
//!   TS 45.005 §2 Table 2-2.
//! - [`modulation`]: what the spectrum of a modulated carrier looks like.
//! - [`phy`]: channel selection, frequency correction and synchronisation
//!   bursts.
//! - [`coding`]: channel decoding of the synchronisation and broadcast control
//!   channels.
//! - [`rr`]: broadcast messages, so far the synchronisation channel
//!   information.
//! - [`frame`]: TDMA frame numbers.
//! - [`sync`]: from baseband samples to the identity code and frame number of a
//!   cell.
//! - [`bcch`]: from there to the octets of its broadcast blocks.
//!
//! Planned, added in their milestones (`docs/development/roadmap.md`): `l2`
//! (LAPDm Bbis frames, M5) and System Information in `rr` (M5). This crate does not depend on any SDR crate: it consumes sample
//! buffers, not devices.

pub mod band;
pub mod bcch;
pub mod coding;
pub mod frame;
pub mod modulation;
pub mod phy;
pub mod rr;
pub mod sync;

pub use band::{Arfcn, Band, CHANNEL_SPACING_HZ};
pub use frame::FrameNumber;
