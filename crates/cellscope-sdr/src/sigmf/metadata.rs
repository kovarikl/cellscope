//! The `SigMF` metadata fields Cellscope uses. Names and types follow the
//! official v1.2.6 JSON schema; unknown fields are ignored when reading.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::SigMfError;
use crate::capabilities::Gain;
use crate::config::GainSetting;

/// `SigMF` version written to `core:version`.
pub(super) const SIGMF_VERSION: &str = "1.2.6";

/// Name of the `cellscope:` namespace in `core:extensions`.
pub(super) const EXTENSION_NAME: &str = "cellscope";

/// Version of the `cellscope:` extension keys (`docs/testing/fixtures.md`).
pub const EXTENSION_VERSION: &str = "1.0.0";

/// The content of a `.sigmf-meta` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metadata {
    /// Properties of the whole recording.
    pub global: Global,
    /// Capture segments in file order.
    pub captures: Vec<Capture>,
    /// Annotations, passed through uninterpreted.
    #[serde(default)]
    pub annotations: Vec<Value>,
}

/// The `global` object.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Global {
    /// Sample format (`cu8`, `cf32_le`).
    #[serde(rename = "core:datatype")]
    pub datatype: String,
    /// `SigMF` version of the file.
    #[serde(rename = "core:version")]
    pub version: String,
    /// Sample rate in hertz.
    #[serde(rename = "core:sample_rate", skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<f64>,
    /// SHA-512 of the data file, hexadecimal.
    #[serde(rename = "core:sha512", skip_serializing_if = "Option::is_none")]
    pub sha512: Option<String>,
    /// Receiver hardware.
    #[serde(rename = "core:hw", skip_serializing_if = "Option::is_none")]
    pub hw: Option<String>,
    /// Recording software.
    #[serde(rename = "core:recorder", skip_serializing_if = "Option::is_none")]
    pub recorder: Option<String>,
    /// Free text.
    #[serde(rename = "core:description", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Who made the recording.
    #[serde(rename = "core:author", skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// License URL.
    #[serde(rename = "core:license", skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// Interleaved channels; absent means 1.
    #[serde(rename = "core:num_channels", skip_serializing_if = "Option::is_none")]
    pub num_channels: Option<u64>,
    /// Non-sample bytes at the end of the data file.
    #[serde(
        rename = "core:trailing_bytes",
        skip_serializing_if = "Option::is_none"
    )]
    pub trailing_bytes: Option<u64>,
    /// Name of a data file that is not a `.sigmf-data` file.
    #[serde(rename = "core:dataset", skip_serializing_if = "Option::is_none")]
    pub dataset: Option<String>,
    /// Whether the recording intentionally has no data file.
    #[serde(rename = "core:metadata_only", skip_serializing_if = "Option::is_none")]
    pub metadata_only: Option<bool>,
    /// Extensions in use.
    #[serde(rename = "core:extensions", skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<Extension>,
    /// Observations expected from the recording and how they were established.
    /// Opaque here, because this crate knows no protocol.
    #[serde(rename = "cellscope:expected", skip_serializing_if = "Option::is_none")]
    pub expected: Option<Value>,
    /// Who recorded it, where (coarsely), with which antenna and conditions.
    #[serde(
        rename = "cellscope:provenance",
        skip_serializing_if = "Option::is_none"
    )]
    pub provenance: Option<String>,
}

/// An entry of `core:extensions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extension {
    /// Namespace.
    pub name: String,
    /// Version of the extension.
    pub version: String,
    /// Whether a reader may ignore it.
    pub optional: bool,
}

/// A capture segment: samples recorded without a break or retune.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Capture {
    /// Index of the segment's first sample in the data file.
    #[serde(rename = "core:sample_start")]
    pub sample_start: u64,
    /// Index of that sample in the original stream, counting lost samples.
    #[serde(
        rename = "core:global_index",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub global_index: Option<u64>,
    /// Centre frequency in hertz.
    #[serde(
        rename = "core:frequency",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub frequency: Option<f64>,
    /// UTC time of the first sample, ISO 8601.
    #[serde(
        rename = "core:datetime",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub datetime: Option<String>,
    /// Non-sample bytes before the segment.
    #[serde(
        rename = "core:header_bytes",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub header_bytes: Option<u64>,
    /// Receiver gain in effect.
    #[serde(
        rename = "cellscope:gain",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub gain: Option<RecordedGain>,
    /// Frequency correction in effect, in parts per million.
    #[serde(
        rename = "cellscope:ppm",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub ppm: Option<i32>,
}

/// The value of `cellscope:gain`: decibels, or the string `"auto"`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RecordedGain {
    /// A fixed gain in decibels.
    Db(f64),
    /// Automatic gain control.
    Automatic(AutoKeyword),
}

/// The JSON string `"auto"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoKeyword {
    /// Serialised as `"auto"`.
    #[serde(rename = "auto")]
    Auto,
}

impl From<GainSetting> for RecordedGain {
    fn from(setting: GainSetting) -> Self {
        match setting {
            GainSetting::Automatic => Self::Automatic(AutoKeyword::Auto),
            GainSetting::Manual(gain) => Self::Db(gain.as_db()),
        }
    }
}

impl TryFrom<RecordedGain> for GainSetting {
    type Error = SigMfError;

    fn try_from(gain: RecordedGain) -> Result<Self, SigMfError> {
        match gain {
            RecordedGain::Automatic(AutoKeyword::Auto) => Ok(Self::Automatic),
            RecordedGain::Db(db) if db.abs() <= 1000.0 => {
                // Within +-10000 by the guard above.
                #[allow(clippy::cast_possible_truncation)]
                let tenths = (db * 10.0).round() as i32;
                Ok(Self::Manual(Gain::from_tenths_db(tenths)))
            }
            RecordedGain::Db(db) => Err(SigMfError::Invalid(format!("cellscope:gain is {db} dB"))),
        }
    }
}

/// Formats a time as UTC ISO 8601 with microseconds, e.g.
/// `2026-12-22T10:00:00.000000Z`. `None` before 1970.
#[must_use]
pub fn format_utc(time: SystemTime) -> Option<String> {
    let since_epoch: Duration = time.duration_since(UNIX_EPOCH).ok()?;
    let seconds = since_epoch.as_secs();
    let (hour, minute, second) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);

    // Gregorian calendar from a day count, in years that begin on 1 March so
    // that the leap day comes last. 719468 days separate 0000-03-01 from
    // 1970-01-01; 146097 days are one 400-year cycle.
    let days = seconds / 86_400 + 719_468;
    let (era, day_of_era) = (days / 146_097, days % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // Months from March; 153 days in each five-month group from March.
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    let micros = since_epoch.subsec_micros();
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{micros:06}Z"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formatting_matches_the_date_command() {
        // Vector set TIME-UTC-1 (docs/testing/validation.md): `date -u -r N`.
        for (seconds, expected) in [
            (0, "1970-01-01T00:00:00.000000Z"),
            (951_782_400, "2000-02-29T00:00:00.000000Z"),
            (951_868_799, "2000-02-29T23:59:59.000000Z"),
            (951_868_800, "2000-03-01T00:00:00.000000Z"),
            (1_735_689_599, "2024-12-31T23:59:59.000000Z"),
            (1_798_020_000, "2026-12-23T10:00:00.000000Z"),
            (4_107_542_400, "2100-03-01T00:00:00.000000Z"),
        ] {
            let time = UNIX_EPOCH + Duration::from_secs(seconds);
            assert_eq!(format_utc(time).as_deref(), Some(expected));
        }
        let time = UNIX_EPOCH + Duration::from_micros(1_500_000);
        assert_eq!(
            format_utc(time).as_deref(),
            Some("1970-01-01T00:00:01.500000Z")
        );
        assert_eq!(format_utc(UNIX_EPOCH - Duration::from_secs(1)), None);
    }

    #[test]
    fn gain_is_a_number_or_auto() {
        let gain = |t| GainSetting::Manual(Gain::from_tenths_db(t));
        for (setting, json) in [
            (gain(496), "49.6"),
            (gain(0), "0.0"),
            (gain(-10), "-1.0"),
            (GainSetting::Automatic, "\"auto\""),
        ] {
            let recorded = RecordedGain::from(setting);
            assert_eq!(serde_json::to_string(&recorded).unwrap(), json);
            let parsed: RecordedGain = serde_json::from_str(json).unwrap();
            assert_eq!(GainSetting::try_from(parsed).unwrap(), setting);
        }
        assert!(serde_json::from_str::<RecordedGain>("\"high\"").is_err());
        assert!(GainSetting::try_from(RecordedGain::Db(1e9)).is_err());
    }
}
