//! Scanning bands for GSM cells.
//!
//! [`ScanConfig::plan`] checks a configuration against a source, and
//! [`scan::start`] runs it on threads of its own: it surveys the bands, decodes
//! the broadcast channels it finds and reports the cells, with events on the way.
//! Its documentation has an example.
//!
//! The steps are also available as plain blocking calls:
//!
//! 1. [`plan`]: which centre frequencies cover the channels of a band
//!    ([`SurveyPlan::new`]).
//! 2. [`survey`]: receive at each of them and measure every channel
//!    ([`survey::survey`], or [`Surveyor`] hop by hop).
//! 3. [`detect`]: which channels hold a carrier ([`detect::detect`]).
//! 4. [`decode`]: the cells and messages in the baseband of one channel.
//! 5. [`cells`]: many receptions combined into one observation per cell.
//!
//! With the feature `serde`, `export` turns results into documents with a
//! versioned schema.
//!
//! ```
//! use cellscope_core::Frequency;
//! use cellscope_gsm::Band;
//! use cellscope_scanner::{DetectionConfig, SurveyConfig, SurveyPlan, detect, survey};
//! use cellscope_sdr::synthetic::{Scene, Tone};
//! use cellscope_sdr::{IqSource, SyntheticSource};
//!
//! let mut source = SyntheticSource::new(Scene {
//!     tuning: Band::PGsm900.downlink_band(),
//!     tones: vec![Tone { frequency: Frequency::from_hz(947_400_000), amplitude: 0.1 }],
//!     noise_rms: 0.01,
//!     seed: 1,
//!     length: None,
//! });
//! let config = SurveyConfig {
//!     dwell: std::time::Duration::from_millis(5),
//!     ..SurveyConfig::default()
//! };
//! let plan = SurveyPlan::new(Band::PGsm900, source.capabilities(), config.sample_rate_hz)?;
//! let survey = survey::survey(&mut source, &plan, &config)?;
//! let candidates = detect::detect(&survey.levels, &DetectionConfig::default());
//! assert_eq!(candidates.len(), 1);
//! assert_eq!(candidates[0].channel.arfcn.get(), 62);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! All levels are relative to the full scale of the receiver (dBFS) or to the
//! noise floor. Nothing here is calibrated, so there are no absolute powers.

mod capture;
pub mod cells;
pub mod config;
pub mod decode;
pub mod detect;
#[cfg(feature = "serde")]
pub mod export;
pub mod plan;
pub mod scan;
pub mod survey;

pub use cells::{CellKey, CellObservation, Cells, Level, Quality};
pub use config::{ChannelSelection, ConfigError, ScanConfig, ScanMode, ScanPlan};
pub use detect::{Candidate, DetectionConfig, Shape};
pub use plan::{Channel, Hop, PlanError, SurveyPlan};
pub use scan::{
    Event, Events, FinishReason, ScanError, ScanEvent, ScanHandle, ScanResult, ScanSnapshot,
};
pub use survey::{ChannelLevel, Snapshot, Survey, SurveyConfig, SurveyError, Surveyor};
