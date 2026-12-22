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
//!
//! Planned modules, added in their milestones (`docs/development/roadmap.md`):
//! `phy` (bursts, GMSK, synchronisation — M3), `coding` (convolutional code,
//! Fire code, interleaving — M4), `l2` (LAPDm Bbis frames — M5) and `rr`
//! (System Information parsing — M5). This crate does not depend on any SDR
//! crate: it consumes sample buffers, not devices.

pub mod band;
pub mod modulation;

pub use band::{Arfcn, Band, CHANNEL_SPACING_HZ};
