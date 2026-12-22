//! Support for testing [`crate::IqSource`] implementations and their users:
//! the [`conformance`] suite and a scripted [`MockSource`].
//!
//! Part of the normal library because backend crates and later the scanner
//! need it from their own test targets.

pub mod conformance;
mod mock;

pub use mock::{MockSource, MockStep};
