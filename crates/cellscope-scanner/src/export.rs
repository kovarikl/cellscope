//! Results as documents for other programs (ADR 0012). Needs the feature
//! `serde`.
//!
//! These types define the exported fields, their names, units and precision;
//! `docs/output-formats.md` describes them. They are separate from the types of
//! the scanner, so that changing those does not change the documents unnoticed.
//!
//! Values are rounded to what a receiver without calibration can tell. That also
//! makes the results of one recording the same on every platform, although the
//! last bits of the computations differ.

use std::time::Duration;

use cellscope_gsm::rr::NeighbourList;
use cellscope_gsm::rr::identity::LocationArea;
use cellscope_gsm::rr::sch::Bsic;
use cellscope_gsm::{Arfcn, Band};
use cellscope_sdr::sigmf::format_utc;
use serde::Serialize;

use crate::cells::{CellObservation, Quality};
use crate::decode::Messages;
use crate::detect::{Candidate, Shape};
use crate::scan::{FinishReason, ScanResult, Statistics};

/// Version of the documents. Increases when a field is removed or renamed, or
/// changes its meaning. New fields can appear without a new version.
pub const SCHEMA_VERSION: u32 = 1;

/// How a scan ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Everything was scanned.
    Completed,
    /// It was ended early.
    Cancelled,
    /// It could not go on; see [`Report::error`].
    Failed,
}

/// A whole result.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// [`SCHEMA_VERSION`].
    pub schema_version: u32,
    /// How the scan ended. If not completed, the rest is what was found so far.
    pub status: Status,
    /// Why it failed.
    pub error: Option<String>,
    /// UTC time of the start, ISO 8601.
    pub started: Option<String>,
    /// How long it took, in seconds.
    pub duration_s: Option<f64>,
    /// The bands that were to be scanned.
    pub bands: Vec<Band>,
    /// The cells by ascending frequency.
    pub cells: Vec<Cell>,
    /// Channels that stood out in the survey, by ascending frequency.
    pub candidates: Vec<Carrier>,
    /// Channels that the source could not receive, by band.
    pub untunable: Vec<Channels>,
    /// Totals.
    pub statistics: Statistics,
}

/// One cell.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cell {
    /// Band that was scanned.
    pub band: Band,
    /// Channel of the BCCH carrier.
    pub arfcn: Arfcn,
    /// Nominal downlink frequency of the channel in hertz.
    pub frequency_hz: u64,
    /// Base station identity code, 0 to 63.
    pub bsic: Bsic,
    /// 0, or the number of cells with the same channel and code found before.
    pub index: u32,
    /// Level of the channel relative to full scale in dB. Uncalibrated.
    pub level_dbfs: Option<f64>,
    /// Level above the local noise floor in dB.
    pub above_floor_db: Option<f64>,
    /// Distance of the carrier from its nominal frequency in hertz. Includes the
    /// error of the receiver.
    pub offset_hz: i64,
    /// Fit of the channel model, 0 to 1.
    pub fit: f64,
    /// Decode statistics.
    pub quality: Quality,
    /// Country, network and location area.
    pub location_area: Option<LocationArea>,
    /// Cell identity.
    pub cell_identity: Option<u16>,
    /// Neighbour cells.
    pub neighbours: Option<NeighbourList>,
    /// First reception, in seconds since the start of the scan.
    pub first_seen_s: Option<f64>,
    /// Last reception, in seconds since the start of the scan.
    pub last_seen_s: Option<f64>,
    /// The latest System Information message of each type.
    pub messages: Messages,
}

/// A channel that stood out from the noise.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Carrier {
    /// Band that was scanned.
    pub band: Band,
    /// The channel.
    pub arfcn: Arfcn,
    /// Nominal downlink frequency of the channel in hertz.
    pub frequency_hz: u64,
    /// Level relative to full scale in dB. Uncalibrated.
    pub level_dbfs: f64,
    /// Level above the local noise floor in dB.
    pub above_floor_db: f64,
    /// What the spectrum looks like.
    pub shape: Shape,
}

/// Channels of one band.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Channels {
    /// The band.
    pub band: Band,
    /// The channels, by ascending frequency.
    pub arfcns: Vec<Arfcn>,
}

impl Report {
    /// The document for a result.
    #[must_use]
    pub fn new(result: &ScanResult) -> Self {
        let (status, error) = match &result.reason {
            FinishReason::Completed => (Status::Completed, None),
            FinishReason::Cancelled => (Status::Cancelled, None),
            FinishReason::Failed(error) => (Status::Failed, Some(error.to_string())),
        };
        let mut candidates: Vec<_> = result.candidates.iter().map(Carrier::new).collect();
        candidates.sort_by_key(|carrier| carrier.frequency_hz);
        let mut untunable: Vec<Channels> = Vec::new();
        for &(band, channel) in &result.untunable {
            match untunable.last_mut() {
                Some(last) if last.band == band => last.arfcns.push(channel.arfcn),
                _ => untunable.push(Channels {
                    band,
                    arfcns: vec![channel.arfcn],
                }),
            }
        }
        Self {
            schema_version: SCHEMA_VERSION,
            status,
            error,
            started: format_utc(result.started),
            duration_s: Some(seconds(result.duration)),
            bands: result.bands.clone(),
            cells: result
                .cells_by_frequency()
                .into_iter()
                .map(Cell::new)
                .collect(),
            candidates,
            untunable,
            statistics: result.statistics,
        }
    }

    /// Removes everything that was read from a clock. For recordings: when they
    /// were evaluated says nothing about the cells, and without it the same
    /// recordings always give the same document.
    #[must_use]
    pub fn without_times(mut self) -> Self {
        self.started = None;
        self.duration_s = None;
        for cell in &mut self.cells {
            cell.first_seen_s = None;
            cell.last_seen_s = None;
        }
        self
    }
}

impl Cell {
    fn new(cell: &CellObservation) -> Self {
        // Offsets are limited to the 20 kHz that synchronisation searches.
        #[allow(clippy::cast_possible_truncation)]
        let offset_hz = cell.offset_hz.round() as i64;
        Self {
            band: cell.key.band,
            arfcn: cell.key.arfcn,
            frequency_hz: cell.channel.frequency.as_hz(),
            bsic: cell.key.bsic,
            index: cell.key.index,
            level_dbfs: cell.level.map(|level| round(level.dbfs, 10.0)),
            above_floor_db: cell.level.map(|level| round(level.above_floor_db, 10.0)),
            offset_hz,
            fit: round(cell.fit, 100.0),
            quality: cell.quality,
            location_area: cell.location_area(),
            cell_identity: cell.cell_identity(),
            neighbours: cell.neighbours(),
            first_seen_s: Some(seconds(cell.first_seen)),
            last_seen_s: Some(seconds(cell.last_seen)),
            messages: cell.messages.clone(),
        }
    }
}

impl Carrier {
    fn new((band, candidate): &(Band, Candidate)) -> Self {
        Self {
            band: *band,
            arfcn: candidate.channel.arfcn,
            frequency_hz: candidate.channel.frequency.as_hz(),
            level_dbfs: round(candidate.level_dbfs, 10.0),
            above_floor_db: round(candidate.above_floor_db, 10.0),
            shape: candidate.shape,
        }
    }
}

/// Rounds to a multiple of `1 / steps`. Never gives -0.
fn round(value: f64, steps: f64) -> f64 {
    (value * steps).round() / steps + 0.0
}

/// Seconds, to the millisecond.
fn seconds(duration: Duration) -> f64 {
    round(duration.as_secs_f64(), 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::{CellKey, Level};
    use crate::plan::Channel;
    use crate::scan::ScanError;
    use cellscope_core::Frequency;
    use std::sync::Arc;
    use std::time::SystemTime;

    fn cell(khz: u64, bsic: u8, index: u32) -> CellObservation {
        let arfcn = Arfcn::new(7).unwrap();
        CellObservation {
            key: CellKey {
                band: Band::EGsm900,
                arfcn,
                bsic: Bsic::new(bsic).unwrap(),
                index,
            },
            channel: Channel {
                arfcn,
                frequency: Frequency::from_khz(khz).unwrap(),
            },
            level: Some(Level {
                dbfs: -20.06,
                above_floor_db: -0.04,
            }),
            offset_hz: -0.4,
            fit: 0.987,
            quality: Quality::default(),
            messages: Messages::default(),
            first_seen: Duration::from_micros(1_234_567),
            last_seen: Duration::from_secs(2),
        }
    }

    fn result(reason: FinishReason) -> ScanResult {
        ScanResult {
            reason,
            bands: vec![Band::EGsm900],
            cells: vec![
                cell(936_600, 9, 1),
                cell(936_600, 9, 0),
                cell(936_400, 60, 0),
            ],
            candidates: Vec::new(),
            untunable: [(Band::EGsm900, 1), (Band::EGsm900, 2), (Band::Gsm850, 128)]
                .map(|(band, n)| {
                    let arfcn = Arfcn::new(n).unwrap();
                    let frequency = band.downlink(arfcn).unwrap();
                    (band, Channel { arfcn, frequency })
                })
                .to_vec(),
            statistics: Statistics::default(),
            // 2001-09-09T01:46:40Z, known as the time 10^9.
            started: SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000),
            duration: Duration::from_millis(1500),
        }
    }

    #[test]
    fn values_are_rounded_and_ordered() {
        let report = Report::new(&result(FinishReason::Completed));
        let order: Vec<_> = report
            .cells
            .iter()
            .map(|cell| (cell.frequency_hz, cell.bsic.get(), cell.index))
            .collect();
        let expected = [
            (936_400_000, 60, 0),
            (936_600_000, 9, 0),
            (936_600_000, 9, 1),
        ];
        assert_eq!(order, expected);
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["schema_version"], 1);
        assert_eq!(json["status"], "completed");
        assert_eq!(json["started"], "2001-09-09T01:46:40.000000Z");
        assert_eq!(json["duration_s"], 1.5);
        let untunable = serde_json::json!([
            { "band": "egsm900", "arfcns": [1, 2] },
            { "band": "gsm850", "arfcns": [128] },
        ]);
        assert_eq!(json["untunable"], untunable);
        assert_eq!(json["bands"], serde_json::json!(["egsm900"]));
        let cell = &json["cells"][0];
        assert_eq!(cell["level_dbfs"], -20.1);
        // Not "-0.0" and "-0".
        assert_eq!(cell["above_floor_db"].to_string(), "0.0");
        assert_eq!(cell["offset_hz"].to_string(), "0");
        assert_eq!(cell["fit"], 0.99);
        assert_eq!(cell["first_seen_s"], 1.235);
        assert!(cell["location_area"].is_null());
    }

    #[test]
    fn times_can_be_left_out() {
        let report = Report::new(&result(FinishReason::Cancelled)).without_times();
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["status"], "cancelled");
        for value in [
            &json["started"],
            &json["duration_s"],
            &json["cells"][2]["first_seen_s"],
            &json["cells"][2]["last_seen_s"],
        ] {
            assert!(value.is_null());
        }
    }

    #[test]
    fn a_failure_is_told_with_the_results_so_far() {
        let reason = FinishReason::Failed(Arc::new(ScanError::Stalled));
        let report = Report::new(&result(reason));
        assert_eq!(report.status, Status::Failed);
        let error = report.error.unwrap();
        assert_eq!(error, "the source stopped delivering samples");
        assert_eq!(report.cells.len(), 3);
    }
}
