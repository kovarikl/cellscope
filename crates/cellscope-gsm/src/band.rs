//! GSM frequency bands and the fixed ARFCN-to-carrier-frequency designation.
//!
//! Source: 3GPP TS 45.005 V19.0.0 §2 "Frequency bands and channel
//! arrangement", band list items iii), iv), viii)–xi), xiii)–xv) and
//! Table 2-2 "Fixed designation of ARFCN". Traceability: requirement
//! `GSM-FREQ-001`..`GSM-FREQ-004` in `docs/standards/traceability.md`.
//!
//! Terminology follows the specification: `Fl(n)` is the carrier frequency of
//! ARFCN `n` in the lower band (mobile transmit, base receive, i.e. uplink)
//! and `Fu(n)` the frequency in the upper band (base transmit, mobile
//! receive, i.e. downlink). A passive scanner receives the downlink.
//!
//! Not covered: the dynamically mapped ARFCNs of Table 2-1 (T-GSM 380/410/810,
//! GSM 710/750 and the dynamic variants of DCS 1800/PCS 1900). Those depend on
//! System Information type 14/15 parameters (TS 44.018) and are out of the
//! initial scope.

use cellscope_core::{Frequency, FrequencyRange};
use core::fmt;

/// GSM carrier spacing: "The channel spacing is 200 kHz." (TS 45.005 §2).
pub const CHANNEL_SPACING_HZ: u64 = 200_000;

/// An absolute radio frequency channel number.
///
/// An ARFCN identifies a carrier only together with a [`Band`]: ARFCNs
/// 512–810 mean different frequencies in DCS 1800 and PCS 1900 (TS 45.005
/// §2, `BAND_INDICATOR`). Table 2-2 uses values 0..=1023.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Arfcn(u16);

impl Arfcn {
    /// Largest ARFCN value appearing in TS 45.005 Table 2-2.
    pub const MAX: u16 = 1023;

    /// Creates an ARFCN, or `None` if `value > 1023`.
    #[must_use]
    pub const fn new(value: u16) -> Option<Self> {
        if value <= Self::MAX {
            Some(Self(value))
        } else {
            None
        }
    }

    /// The numeric channel number.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

impl fmt::Display for Arfcn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A GSM band with a fixed ARFCN designation (TS 45.005 Table 2-2).
///
/// P-GSM, E-GSM, R-GSM and ER-GSM 900 are nested: each later band includes
/// the earlier ones (TS 45.005 §2 x), xi), xv)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Band {
    /// GSM 450.
    Gsm450,
    /// GSM 480.
    Gsm480,
    /// GSM 850.
    Gsm850,
    /// Standard or primary GSM 900 band.
    PGsm900,
    /// Extended GSM 900 band (includes P-GSM 900).
    EGsm900,
    /// Railways GSM 900 band (includes E-GSM 900).
    RGsm900,
    /// Extended railways GSM 900 band (includes R-GSM 900).
    ErGsm900,
    /// DCS 1800.
    Dcs1800,
    /// PCS 1900.
    Pcs1900,
}

/// As [`Band::id`].
#[cfg(feature = "serde")]
impl serde::Serialize for Band {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.id())
    }
}

/// One contiguous ARFCN run of Table 2-2 with its `Fl(n)` formula:
/// `Fl(n) = origin_hz + 200 kHz * (n - index_offset)`.
struct Segment {
    first: u16,
    last: u16,
    origin_hz: u64,
    index_offset: u16,
}

const fn seg(first: u16, last: u16, origin_hz: u64, index_offset: u16) -> Segment {
    Segment {
        first,
        last,
        origin_hz,
        index_offset,
    }
}

// Table 2-2, transcribed from TS 45.005 V19.0.0. Formulas in MHz:
/// GSM 450: `Fl(n) = 450.6 + 0.2*(n-259)`, 259 ≤ n ≤ 293.
const GSM450: &[Segment] = &[seg(259, 293, 450_600_000, 259)];
/// GSM 480: `Fl(n) = 479 + 0.2*(n-306)`, 306 ≤ n ≤ 340.
const GSM480: &[Segment] = &[seg(306, 340, 479_000_000, 306)];
/// GSM 850: `Fl(n) = 824.2 + 0.2*(n-128)`, 128 ≤ n ≤ 251.
const GSM850: &[Segment] = &[seg(128, 251, 824_200_000, 128)];
/// P-GSM 900: `Fl(n) = 890 + 0.2*n`, 1 ≤ n ≤ 124.
const P_GSM900: &[Segment] = &[seg(1, 124, 890_000_000, 0)];
/// `Fl(n) = 890 + 0.2*n`, 0 ≤ n ≤ 124: the low run of E/R/ER-GSM 900.
const GSM900_LOW: Segment = seg(0, 124, 890_000_000, 0);
/// Origin for the high runs, `Fl(n) = 890 + 0.2*(n-1024)`, rewritten as
/// `(890 - 1024*0.2) + 0.2*n` so the arithmetic stays unsigned.
const GSM900_HIGH_ORIGIN_HZ: u64 = 890_000_000 - 1024 * 200_000;
/// E-GSM 900: low run, plus 975 ≤ n ≤ 1023.
const E_GSM900: &[Segment] = &[GSM900_LOW, seg(975, 1023, GSM900_HIGH_ORIGIN_HZ, 0)];
/// R-GSM 900: low run, plus 955 ≤ n ≤ 1023.
const R_GSM900: &[Segment] = &[GSM900_LOW, seg(955, 1023, GSM900_HIGH_ORIGIN_HZ, 0)];
/// ER-GSM 900: low run, plus 940 ≤ n ≤ 1023.
const ER_GSM900: &[Segment] = &[GSM900_LOW, seg(940, 1023, GSM900_HIGH_ORIGIN_HZ, 0)];
/// DCS 1800: `Fl(n) = 1710.2 + 0.2*(n-512)`, 512 ≤ n ≤ 885.
const DCS1800: &[Segment] = &[seg(512, 885, 1_710_200_000, 512)];
/// PCS 1900: `Fl(n) = 1850.2 + 0.2*(n-512)`, 512 ≤ n ≤ 810.
const PCS1900: &[Segment] = &[seg(512, 810, 1_850_200_000, 512)];

// Band edges in `Band::downlink_band` come from the §2 band list; ARFCN
// formulas from the Table 2-2 constants above.
impl Band {
    /// All bands with a fixed ARFCN designation, in Table 2-2 order of
    /// frequency.
    pub const ALL: [Self; 9] = [
        Self::Gsm450,
        Self::Gsm480,
        Self::Gsm850,
        Self::PGsm900,
        Self::EGsm900,
        Self::RGsm900,
        Self::ErGsm900,
        Self::Dcs1800,
        Self::Pcs1900,
    ];

    fn segments(self) -> &'static [Segment] {
        match self {
            Self::Gsm450 => GSM450,
            Self::Gsm480 => GSM480,
            Self::Gsm850 => GSM850,
            Self::PGsm900 => P_GSM900,
            Self::EGsm900 => E_GSM900,
            Self::RGsm900 => R_GSM900,
            Self::ErGsm900 => ER_GSM900,
            Self::Dcs1800 => DCS1800,
            Self::Pcs1900 => PCS1900,
        }
    }

    /// Duplex spacing `Fu(n) - Fl(n)` in hertz (Table 2-2).
    #[must_use]
    pub const fn duplex_spacing_hz(self) -> u64 {
        match self {
            Self::Gsm450 | Self::Gsm480 => 10_000_000,
            Self::Gsm850 | Self::PGsm900 | Self::EGsm900 | Self::RGsm900 | Self::ErGsm900 => {
                45_000_000
            }
            Self::Dcs1800 => 95_000_000,
            Self::Pcs1900 => 80_000_000,
        }
    }

    /// Base-transmit (downlink) band edges as stated in the TS 45.005 §2 band
    /// list. Carrier centres lie inside this range; the range itself also
    /// includes guard spectrum at the edges.
    #[must_use]
    pub fn downlink_band(self) -> FrequencyRange {
        let (lo, hi) = match self {
            Self::Gsm450 => (460_400_000, 467_600_000),
            Self::Gsm480 => (488_800_000, 496_000_000),
            Self::Gsm850 => (869_000_000, 894_000_000),
            Self::PGsm900 => (935_000_000, 960_000_000),
            Self::EGsm900 => (925_000_000, 960_000_000),
            Self::RGsm900 => (921_000_000, 960_000_000),
            Self::ErGsm900 => (918_000_000, 960_000_000),
            Self::Dcs1800 => (1_805_000_000, 1_880_000_000),
            Self::Pcs1900 => (1_930_000_000, 1_990_000_000),
        };
        // Constant, ordered bounds: construction cannot fail.
        FrequencyRange::new(Frequency::from_hz(lo), Frequency::from_hz(hi))
            .unwrap_or_else(|_| unreachable!("band table bounds are ordered"))
    }

    /// Short machine-friendly name, stable across releases (used in CLI
    /// arguments and exported results).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Gsm450 => "gsm450",
            Self::Gsm480 => "gsm480",
            Self::Gsm850 => "gsm850",
            Self::PGsm900 => "pgsm900",
            Self::EGsm900 => "egsm900",
            Self::RGsm900 => "rgsm900",
            Self::ErGsm900 => "ergsm900",
            Self::Dcs1800 => "dcs1800",
            Self::Pcs1900 => "pcs1900",
        }
    }

    /// Human-readable name as written in TS 45.005.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Gsm450 => "GSM 450",
            Self::Gsm480 => "GSM 480",
            Self::Gsm850 => "GSM 850",
            Self::PGsm900 => "P-GSM 900",
            Self::EGsm900 => "E-GSM 900",
            Self::RGsm900 => "R-GSM 900",
            Self::ErGsm900 => "ER-GSM 900",
            Self::Dcs1800 => "DCS 1800",
            Self::Pcs1900 => "PCS 1900",
        }
    }

    fn segment_for(self, arfcn: Arfcn) -> Option<&'static Segment> {
        self.segments()
            .iter()
            .find(|s| (s.first..=s.last).contains(&arfcn.0))
    }

    /// Whether `arfcn` is defined for this band.
    #[must_use]
    pub fn contains(self, arfcn: Arfcn) -> bool {
        self.segment_for(arfcn).is_some()
    }

    /// Iterates over every ARFCN of the band, in ascending ARFCN order per
    /// Table 2-2 row (so for E/R/ER-GSM the low-numbered run comes first).
    pub fn arfcns(self) -> impl Iterator<Item = Arfcn> {
        self.segments()
            .iter()
            .flat_map(|s| (s.first..=s.last).map(Arfcn))
    }

    /// Number of ARFCNs in the band.
    #[must_use]
    pub fn channel_count(self) -> usize {
        self.segments()
            .iter()
            .map(|s| usize::from(s.last - s.first) + 1)
            .sum()
    }

    /// Uplink carrier frequency `Fl(n)`, or `None` if `arfcn` is not in the
    /// band.
    #[must_use]
    pub fn uplink(self, arfcn: Arfcn) -> Option<Frequency> {
        let s = self.segment_for(arfcn)?;
        let steps = u64::from(arfcn.0 - s.index_offset);
        Some(Frequency::from_hz(s.origin_hz + CHANNEL_SPACING_HZ * steps))
    }

    /// Downlink carrier frequency `Fu(n) = Fl(n) + duplex spacing`, or `None`
    /// if `arfcn` is not in the band.
    #[must_use]
    pub fn downlink(self, arfcn: Arfcn) -> Option<Frequency> {
        let ul = self.uplink(arfcn)?;
        Some(Frequency::from_hz(ul.as_hz() + self.duplex_spacing_hz()))
    }

    /// The ARFCN whose downlink carrier is exactly `frequency`, if any.
    ///
    /// Frequencies off the channel raster return `None`; mapping a measured
    /// (offset) carrier to its nominal channel is a DSP/scanner concern.
    #[must_use]
    pub fn arfcn_for_downlink(self, frequency: Frequency) -> Option<Arfcn> {
        let ul_hz = frequency.as_hz().checked_sub(self.duplex_spacing_hz())?;
        self.segments().iter().find_map(|s| {
            let delta = ul_hz.checked_sub(s.origin_hz)?;
            if !delta.is_multiple_of(CHANNEL_SPACING_HZ) {
                return None;
            }
            let n = u16::try_from(delta / CHANNEL_SPACING_HZ)
                .ok()?
                .checked_add(s.index_offset)?;
            (s.first..=s.last).contains(&n).then_some(Arfcn(n))
        })
    }

    /// Looks up a band by its [`Band::id`].
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.id() == id)
    }
}

impl fmt::Display for Band {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(n: u16) -> Arfcn {
        Arfcn::new(n).unwrap()
    }

    fn hz(v: u64) -> Option<Frequency> {
        Some(Frequency::from_hz(v))
    }

    /// Golden values computed by hand from the Table 2-2 formulas (provenance:
    /// docs/testing/validation.md, vector set `GSM-FREQ-GOLDEN-1`). They are
    /// literals, not outputs of this module, so a transcription error in the
    /// table data above is caught here.
    #[test]
    fn golden_uplink_downlink_pairs() {
        let cases: &[(Band, u16, u64, u64)] = &[
            (Band::PGsm900, 1, 890_200_000, 935_200_000),
            (Band::PGsm900, 62, 902_400_000, 947_400_000),
            (Band::PGsm900, 124, 914_800_000, 959_800_000),
            (Band::EGsm900, 0, 890_000_000, 935_000_000),
            (Band::EGsm900, 975, 880_200_000, 925_200_000),
            (Band::EGsm900, 1023, 889_800_000, 934_800_000),
            (Band::RGsm900, 955, 876_200_000, 921_200_000),
            (Band::ErGsm900, 940, 873_200_000, 918_200_000),
            (Band::Gsm850, 128, 824_200_000, 869_200_000),
            (Band::Gsm850, 251, 848_800_000, 893_800_000),
            (Band::Dcs1800, 512, 1_710_200_000, 1_805_200_000),
            (Band::Dcs1800, 885, 1_784_800_000, 1_879_800_000),
            (Band::Pcs1900, 512, 1_850_200_000, 1_930_200_000),
            (Band::Pcs1900, 810, 1_909_800_000, 1_989_800_000),
            (Band::Gsm450, 259, 450_600_000, 460_600_000),
            (Band::Gsm450, 293, 457_400_000, 467_400_000),
            (Band::Gsm480, 306, 479_000_000, 489_000_000),
            (Band::Gsm480, 340, 485_800_000, 495_800_000),
        ];
        for &(band, n, ul, dl) in cases {
            assert_eq!(band.uplink(a(n)), hz(ul), "{band} ARFCN {n} uplink");
            assert_eq!(band.downlink(a(n)), hz(dl), "{band} ARFCN {n} downlink");
        }
    }

    #[test]
    fn arfcn_range_boundaries() {
        assert!(!Band::PGsm900.contains(a(0)), "P-GSM starts at ARFCN 1");
        assert!(!Band::PGsm900.contains(a(125)));
        assert!(!Band::EGsm900.contains(a(974)));
        assert!(!Band::RGsm900.contains(a(954)));
        assert!(!Band::ErGsm900.contains(a(939)));
        assert!(Band::Dcs1800.contains(a(885)) && !Band::Dcs1800.contains(a(886)));
        assert!(Band::Pcs1900.contains(a(810)) && !Band::Pcs1900.contains(a(811)));
        assert_eq!(Band::PGsm900.downlink(a(125)), None);
        assert_eq!(Arfcn::new(1024), None);
    }

    #[test]
    fn channel_counts() {
        assert_eq!(Band::PGsm900.channel_count(), 124);
        assert_eq!(Band::EGsm900.channel_count(), 125 + 49);
        assert_eq!(Band::RGsm900.channel_count(), 125 + 69);
        assert_eq!(Band::ErGsm900.channel_count(), 125 + 84);
        assert_eq!(Band::Dcs1800.channel_count(), 374);
        assert_eq!(Band::Pcs1900.channel_count(), 299);
        for band in Band::ALL {
            assert_eq!(band.arfcns().count(), band.channel_count(), "{band}");
        }
    }

    /// Independent cross-check of two separate parts of TS 45.005 §2: every
    /// carrier from the Table 2-2 formula must lie inside the band edges of
    /// the §2 band list, at least half a channel from each edge.
    #[test]
    fn every_carrier_lies_inside_its_band() {
        let half = CHANNEL_SPACING_HZ / 2;
        for band in Band::ALL {
            let edges = band.downlink_band();
            for n in band.arfcns() {
                let dl = band.downlink(n).unwrap().as_hz();
                assert!(
                    dl >= edges.start().as_hz() + half && dl + half <= edges.end().as_hz(),
                    "{band} ARFCN {n} downlink {dl} Hz outside {edges}"
                );
            }
        }
    }

    #[test]
    fn nested_gsm900_bands_agree() {
        // §2 x), xi), xv): each extended band includes the narrower one.
        let nested = [Band::PGsm900, Band::EGsm900, Band::RGsm900, Band::ErGsm900];
        for pair in nested.windows(2) {
            for n in pair[0].arfcns() {
                assert_eq!(pair[0].downlink(n), pair[1].downlink(n), "ARFCN {n}");
            }
        }
    }

    #[test]
    fn downlink_reverse_mapping() {
        for band in Band::ALL {
            for n in band.arfcns() {
                let dl = band.downlink(n).unwrap();
                assert_eq!(band.arfcn_for_downlink(dl), Some(n), "{band} {n}");
            }
        }
        // Off-raster and out-of-band frequencies.
        assert_eq!(
            Band::PGsm900.arfcn_for_downlink(Frequency::from_hz(935_300_000)),
            None
        );
        assert_eq!(
            Band::PGsm900.arfcn_for_downlink(Frequency::from_hz(935_000_000)),
            None
        );
        assert_eq!(
            Band::PGsm900.arfcn_for_downlink(Frequency::from_hz(1_000)),
            None
        );
    }

    #[test]
    fn ids_round_trip_and_are_unique() {
        for band in Band::ALL {
            assert_eq!(Band::from_id(band.id()), Some(band));
        }
        assert_eq!(Band::from_id("gsm900"), None);
    }
}
