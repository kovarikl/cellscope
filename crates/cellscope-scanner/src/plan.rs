//! Planning the centre frequencies of a band survey.

use core::fmt;

use cellscope_core::{Frequency, FrequencyRange};
use cellscope_gsm::{Arfcn, Band, CHANNEL_SPACING_HZ};
use cellscope_sdr::SourceCapabilities;

/// Half a channel.
const HALF_CHANNEL_HZ: u64 = CHANNEL_SPACING_HZ / 2;

/// One channel of a band, by its downlink carrier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Channel {
    /// Channel number within the band that was planned.
    pub arfcn: Arfcn,
    /// Nominal downlink carrier frequency.
    pub frequency: Frequency,
}

/// One tuning step and the channels to measure there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    /// Centre frequency to tune to.
    pub center: Frequency,
    /// Channels assigned to this hop, by ascending frequency.
    pub channels: Vec<Channel>,
}

/// Which centre frequencies to visit to see every channel of a band once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurveyPlan {
    /// The band.
    pub band: Band,
    /// Sample rate the plan is made for.
    pub sample_rate_hz: u32,
    /// The hops by ascending frequency.
    pub hops: Vec<Hop>,
    /// Channels that the source cannot receive.
    pub untunable: Vec<Channel>,
}

/// Why no plan can be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlanError {
    /// The source does not support this sample rate (Hz).
    SampleRate(u32),
    /// The usable bandwidth at this sample rate (Hz) is below two channels.
    TooNarrow(u32),
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SampleRate(rate) => write!(f, "sample rate {rate} Hz is not supported"),
            Self::TooNarrow(rate) => {
                write!(f, "sample rate {rate} Hz is too low to survey channels")
            }
        }
    }
}

impl std::error::Error for PlanError {}

/// Usable distance from the centre frequency: 5/12 of the sample rate, 1.0 MHz
/// at 2.4 MS/s.
///
/// Measured on the RTL-SDR Blog V4 at 2.4 MS/s (`docs/development/hardware.md`):
/// a carrier 0.9 MHz off, the outermost that fits, loses about 1 dB, and
/// signals that alias onto it are at least 29 dB down. Assumed to scale with
/// the sample rate, which was not measured.
#[must_use]
pub const fn usable_half_width_hz(sample_rate_hz: u32) -> u64 {
    sample_rate_hz as u64 * 5 / 12
}

impl SurveyPlan {
    /// Plans a survey of `band` on a source with these capabilities.
    ///
    /// Where the source can tune freely, every centre lies on the boundary
    /// between two channels, so that a receiver's DC offset falls outside the
    /// measurement of both.
    ///
    /// # Errors
    ///
    /// [`PlanError`] if the sample rate is unsupported or too low. Channels out
    /// of the source's reach are not an error; see
    /// [`untunable`](Self::untunable).
    pub fn new(
        band: Band,
        capabilities: &SourceCapabilities,
        sample_rate_hz: u32,
    ) -> Result<Self, PlanError> {
        let supported = |r: &core::ops::RangeInclusive<u32>| r.contains(&sample_rate_hz);
        if !capabilities.sample_rates_hz.iter().any(supported) {
            return Err(PlanError::SampleRate(sample_rate_hz));
        }
        // Channel pairs around a centre on a channel boundary.
        let pairs = usable_half_width_hz(sample_rate_hz) / CHANNEL_SPACING_HZ;
        if pairs == 0 {
            return Err(PlanError::TooNarrow(sample_rate_hz));
        }
        // Farthest carrier from the centre whose whole channel is usable.
        let reach_hz = usable_half_width_hz(sample_rate_hz) - HALF_CHANNEL_HZ;
        let preferred_hz = pairs * CHANNEL_SPACING_HZ - HALF_CHANNEL_HZ;

        let mut channels = channels(band).into_iter().peekable();
        let mut hops = Vec::new();
        let mut untunable = Vec::new();
        while let Some(first) = channels.next() {
            let Some(center) = center(first.frequency, preferred_hz, reach_hz, capabilities) else {
                untunable.push(first);
                continue;
            };
            let mut hop = vec![first];
            while let Some(next) =
                channels.next_if(|c| c.frequency.as_hz() <= center.as_hz() + reach_hz)
            {
                hop.push(next);
            }
            hops.push(Hop {
                center,
                channels: hop,
            });
        }
        Ok(Self {
            band,
            sample_rate_hz,
            hops,
            untunable,
        })
    }
}

/// The channels of a band by ascending frequency.
fn channels(band: Band) -> Vec<Channel> {
    let mut channels: Vec<Channel> = band
        .arfcns()
        .filter_map(|arfcn| {
            Some(Channel {
                arfcn,
                frequency: band.downlink(arfcn)?,
            })
        })
        .collect();
    channels.sort_by_key(|c| c.frequency);
    channels
}

/// The best tunable centre for a hop whose lowest channel is `first`: at the
/// preferred distance, or else the highest one within reach.
fn center(
    first: Frequency,
    preferred_hz: u64,
    reach_hz: u64,
    capabilities: &SourceCapabilities,
) -> Option<Frequency> {
    let hz = first.as_hz();
    let preferred = Frequency::from_hz(hz + preferred_hz);
    if capabilities.tuning.can_tune(preferred) {
        return Some(preferred);
    }
    let within_reach = FrequencyRange::new(
        Frequency::from_hz(hz.saturating_sub(reach_hz)),
        Frequency::from_hz(hz + reach_hz),
    )
    .ok()?;
    let parts = capabilities.tuning.tunable_parts(&within_reach);
    parts.last().map(FrequencyRange::end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellscope_sdr::{GainCapabilities, SampleFormat, TuningCapabilities};

    const RATE: u32 = 2_400_000;

    fn capabilities(ranges_khz: &[(u64, u64)]) -> SourceCapabilities {
        let khz = |v| Frequency::from_khz(v).unwrap();
        SourceCapabilities {
            tuning: TuningCapabilities::new(
                ranges_khz
                    .iter()
                    .map(|&(a, b)| FrequencyRange::new(khz(a), khz(b)).unwrap())
                    .collect(),
            ),
            sample_rates_hz: vec![225_001..=300_000, 900_001..=3_200_000],
            gain: GainCapabilities::default(),
            native_format: SampleFormat::Cu8,
            correction_ppm: None,
        }
    }

    /// Every channel appears once, in a hop that receives all of it.
    fn assert_covers(plan: &SurveyPlan) {
        let mut seen: Vec<Channel> = plan.untunable.clone();
        for hop in &plan.hops {
            for c in &hop.channels {
                let offset = c.frequency.offset_from(hop.center).unwrap();
                assert!(
                    offset.unsigned_abs() + 100_000 <= usable_half_width_hz(plan.sample_rate_hz),
                    "{} at {}",
                    c.frequency,
                    hop.center
                );
            }
            seen.extend(&hop.channels);
        }
        seen.sort_by_key(|c| c.frequency);
        assert_eq!(seen, channels(plan.band));
    }

    #[test]
    fn e_gsm_900_needs_eighteen_hops() {
        let caps = capabilities(&[(24_000, 1_766_000)]);
        let plan = SurveyPlan::new(Band::EGsm900, &caps, RATE).unwrap();
        assert_covers(&plan);
        assert!(plan.untunable.is_empty());
        // 174 channels, ten per 2 MHz: 17.4. First channel 925.2 MHz, so the
        // first span is 925.1 to 927.1 MHz.
        assert_eq!(plan.hops.len(), 18);
        for (i, hop) in (0_u64..).zip(&plan.hops) {
            assert_eq!(hop.center.as_hz(), 926_100_000 + i * 2_000_000);
        }
        // Across the wrap of the channel numbers at 935 MHz.
        let numbers: Vec<u16> = plan.hops[4]
            .channels
            .iter()
            .map(|c| c.arfcn.get())
            .collect();
        assert_eq!(
            numbers,
            [1015, 1016, 1017, 1018, 1019, 1020, 1021, 1022, 1023, 0]
        );
    }

    #[test]
    fn all_bands_and_rates_are_covered_without_gaps() {
        let caps = capabilities(&[(24_000, 6_000_000)]);
        for band in Band::ALL {
            for rate in [1_000_000, 1_024_000, 2_048_000, RATE, 3_200_000] {
                let plan = SurveyPlan::new(band, &caps, rate).unwrap();
                assert_covers(&plan);
                assert!(plan.untunable.is_empty(), "{band} at {rate}");
                for hop in &plan.hops {
                    // On a channel boundary: 100 kHz from both neighbours.
                    let offset = hop.channels[0].frequency.offset_from(hop.center).unwrap();
                    assert_eq!(offset.rem_euclid(200_000), 100_000);
                }
            }
        }
    }

    #[test]
    fn channels_out_of_reach_are_reported() {
        // No tuning between 930 and 940 MHz: a centre at 930 MHz still reaches
        // 930.9 MHz, one at 940 MHz reaches down to 939.1 MHz.
        let caps = capabilities(&[(24_000, 930_000), (940_000, 950_000)]);
        let plan = SurveyPlan::new(Band::EGsm900, &caps, RATE).unwrap();
        assert_covers(&plan);
        let missing: Vec<u64> = plan
            .untunable
            .iter()
            .map(|c| c.frequency.as_hz() / 1000)
            .collect();
        let expected: Vec<u64> = (931_000..939_100)
            .step_by(200)
            .chain((951_000..=959_800).step_by(200))
            .collect();
        assert_eq!(missing, expected);

        let caps = capabilities(&[(24_000, 1_766_000)]);
        let plan = SurveyPlan::new(Band::Dcs1800, &caps, RATE).unwrap();
        assert!(plan.hops.is_empty());
        assert_eq!(plan.untunable.len(), 374);
    }

    #[test]
    fn recordings_are_planned_at_their_fixed_centres() {
        let caps = capabilities(&[(936_000, 936_000), (938_000, 938_000)]);
        let plan = SurveyPlan::new(Band::PGsm900, &caps, RATE).unwrap();
        assert_covers(&plan);
        let centers: Vec<u64> = plan.hops.iter().map(|h| h.center.as_hz()).collect();
        assert_eq!(centers, [936_000_000, 938_000_000]);
        // 935.2 to 936.8 and 937.2 to 938.8 MHz. 937.0 MHz is 1.0 MHz from
        // either centre and so not wholly inside the usable part.
        assert_eq!(plan.hops[0].channels.len(), 9);
        assert_eq!(plan.hops[1].channels.len(), 9);
        assert_eq!(plan.untunable[0].frequency.as_hz(), 937_000_000);
    }

    #[test]
    fn unusable_sample_rates_are_rejected() {
        let caps = capabilities(&[(24_000, 1_766_000)]);
        for (rate, error) in [
            (500_000, PlanError::SampleRate(500_000)),
            (300_000, PlanError::TooNarrow(300_000)),
        ] {
            assert_eq!(SurveyPlan::new(Band::EGsm900, &caps, rate), Err(error));
        }
    }
}
