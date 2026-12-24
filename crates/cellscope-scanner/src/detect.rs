//! Deciding which measured channels hold a carrier.
//!
//! A channel is a candidate if its power exceeds everything that would be
//! there without a carrier of its own: the noise floor, the leakage of the two
//! adjacent channels, and the alias of a strong signal outside the received
//! bandwidth.
//!
//! The noise floor is local: the lower quartile of the channels within 1 MHz.
//! It follows the receiver's passband and rises inside a wideband signal (such
//! as LTE in a refarmed band), so that a carrier has to stand out from its
//! surroundings. It fails if carriers occupy more than three quarters of the
//! neighbourhood.
//!
//! Power alone cannot tell a GSM carrier from other signals. [`Shape`] says
//! whether the spectrum looks like one; it is a hint for the order of further
//! analysis. Only finding the synchronisation channels proves a cell.

use cellscope_dsp::{db_to_power, power_to_db};
use cellscope_gsm::CHANNEL_SPACING_HZ;
use cellscope_gsm::modulation::{ADJACENT_CHANNEL_LEAKAGE, BOUNDARY_DENSITY};

use crate::plan::Channel;
use crate::survey::ChannelLevel;

/// Limits for [`detect`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectionConfig {
    /// Least level of a candidate above floor and interference, in decibels.
    ///
    /// The default of 2 dB is set by the receiver: its passband is uneven by
    /// about 1 dB. The averaging noise is far smaller, below 0.05 dB for the
    /// default survey (120 kHz for 100 ms are 12 000 independent values).
    pub threshold_db: f64,
    /// Attenuation of signals that alias into the usable passband. The default
    /// of 29 dB is the least measured on the RTL-SDR Blog V4 at 2.4 MS/s.
    pub alias_rejection_db: f64,
    /// Distance up to which channels count for the local noise floor.
    pub floor_reach_hz: u64,
}

impl Default for DetectionConfig {
    fn default() -> Self {
        Self {
            threshold_db: 2.0,
            alias_rejection_db: 29.0,
            floor_reach_hz: 1_000_000,
        }
    }
}

/// What the spectrum of a candidate looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum Shape {
    /// Falls off towards the channel boundaries like a GSM carrier.
    Carrier,
    /// Concentrated in a few kilohertz: an unmodulated tone, typically
    /// interference generated in the receiver.
    Tone,
    /// As strong at the channel boundaries as in the middle: part of a wider
    /// signal, or squeezed between two stronger carriers.
    Broadband,
}

/// A channel that probably holds a signal of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    /// The channel.
    pub channel: Channel,
    /// Power in the measurement bandwidth, relative to full scale.
    pub level_dbfs: f64,
    /// Level above the local noise floor, in decibels.
    pub above_floor_db: f64,
    /// What the signal looks like.
    pub shape: Shape,
}

/// Finds the candidates among the channels of a survey, strongest first.
///
/// `levels` must be sorted by frequency, as in
/// [`Survey::levels`](crate::Survey::levels).
#[must_use]
pub fn detect(levels: &[ChannelLevel], config: &DetectionConfig) -> Vec<Candidate> {
    let floors: Vec<f64> = levels
        .iter()
        .map(|level| floor(levels, level, config.floor_reach_hz))
        .collect();
    // What each channel holds beyond the floor.
    let signals: Vec<f64> = levels
        .iter()
        .zip(&floors)
        .map(|(level, floor)| (level.power - floor).max(0.0))
        .collect();
    // The strongest signal whose channel is at most `within_hz` from a
    // frequency.
    let signal_near = |hz: Option<u64>, within_hz: u64| {
        let Some(hz) = hz else { return 0.0 };
        levels
            .iter()
            .zip(&signals)
            .filter(|(level, _)| level.channel.frequency.as_hz().abs_diff(hz) <= within_hz)
            .fold(0.0, |strongest, (_, &signal)| f64::max(strongest, signal))
    };
    let threshold = db_to_power(config.threshold_db);
    let alias_gain = db_to_power(-config.alias_rejection_db);

    let mut candidates: Vec<Candidate> = levels
        .iter()
        .zip(&floors)
        .filter(|&(level, &floor)| {
            let hz = level.channel.frequency.as_hz();
            let neighbours = signal_near(hz.checked_sub(CHANNEL_SPACING_HZ), 0)
                + signal_near(hz.checked_add(CHANNEL_SPACING_HZ), 0);
            let alias = signal_near(level.alias.map(|f| f.as_hz()), CHANNEL_SPACING_HZ / 2);
            let expected = floor + neighbours * ADJACENT_CHANNEL_LEAKAGE + alias * alias_gain;
            level.power > expected * threshold
        })
        .map(|(level, &floor)| Candidate {
            channel: level.channel,
            level_dbfs: level.dbfs(),
            above_floor_db: power_to_db(level.power / floor),
            shape: shape(level, floor),
        })
        .collect();
    candidates.sort_by(|a, b| b.level_dbfs.total_cmp(&a.level_dbfs));
    candidates
}

/// Level of each channel above its local noise floor, in decibels, whether it is
/// a candidate or not.
pub(crate) fn above_floor_db(levels: &[ChannelLevel], config: &DetectionConfig) -> Vec<f64> {
    levels
        .iter()
        .map(|level| power_to_db(level.power / floor(levels, level, config.floor_reach_hz)))
        .collect()
}

/// Lower quartile of the powers around a channel, itself included.
fn floor(levels: &[ChannelLevel], around: &ChannelLevel, reach_hz: u64) -> f64 {
    let hz = around.channel.frequency.as_hz();
    let mut powers: Vec<f64> = levels
        .iter()
        .filter(|l| l.channel.frequency.as_hz().abs_diff(hz) <= reach_hz)
        .map(|l| l.power)
        .collect();
    powers.sort_by(f64::total_cmp);
    powers
        .get(powers.len().saturating_sub(1) / 4)
        .copied()
        .unwrap_or(around.power)
}

fn shape(level: &ChannelLevel, floor: f64) -> Shape {
    let signal = level.power - floor;
    // The quieter side: a neighbouring carrier raises at most the other one.
    let [low, high] = level.boundary_powers;
    let boundary = low.min(high) - floor;
    // Halfway, in decibels, between a GSM carrier and a flat spectrum.
    let limit = BOUNDARY_DENSITY.sqrt();
    if level.peak_share * level.power > signal / 2.0 {
        Shape::Tone
    } else if boundary < signal * limit {
        Shape::Carrier
    } else {
        Shape::Broadband
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellscope_core::Frequency;
    use cellscope_gsm::Band;

    /// Channels of P-GSM 900 from ARFCN 1, flat noise of power 1 plus GSM
    /// carriers given as (index, power).
    fn levels(count: usize, carriers: &[(usize, f64)]) -> Vec<ChannelLevel> {
        let mut levels: Vec<ChannelLevel> = Band::PGsm900
            .arfcns()
            .take(count)
            .map(|arfcn| ChannelLevel {
                channel: Channel {
                    arfcn,
                    frequency: Band::PGsm900.downlink(arfcn).unwrap(),
                },
                power: 1.0,
                boundary_powers: [1.0; 2],
                peak_share: 0.04,
                alias: None,
            })
            .collect();
        for &(i, power) in carriers {
            levels[i].power += power;
            let side = power * BOUNDARY_DENSITY;
            levels[i].boundary_powers = levels[i].boundary_powers.map(|b| b + side);
            for (neighbour, facing) in [(i.wrapping_sub(1), 1), (i + 1, 0)] {
                if let Some(level) = levels.get_mut(neighbour) {
                    level.power += power * ADJACENT_CHANNEL_LEAKAGE;
                    level.boundary_powers[facing] += side;
                }
            }
        }
        levels
    }

    fn found(levels: &[ChannelLevel]) -> Vec<(u16, Shape)> {
        detect(levels, &DetectionConfig::default())
            .iter()
            .map(|c| (c.channel.arfcn.get(), c.shape))
            .collect()
    }

    #[test]
    fn noise_gives_no_candidates() {
        assert!(detect(&[], &DetectionConfig::default()).is_empty());
        for count in [1, 2, 50] {
            assert!(found(&levels(count, &[])).is_empty());
        }
        // Passband ripple of 1.5 dB peak to peak stays below the threshold.
        let mut uneven = levels(50, &[]);
        for (i, level) in uneven.iter_mut().enumerate() {
            level.power = [1.0, 1.2, 1.41, 1.2][i % 4];
        }
        assert!(found(&uneven).is_empty());
    }

    #[test]
    fn carriers_are_ranked_and_measured() {
        let list = detect(
            &levels(50, &[(10, 99.0), (20, 999.0), (30, 1.0)]),
            &DetectionConfig::default(),
        );
        let summary: Vec<_> = list
            .iter()
            .map(|c| (c.channel.arfcn.get(), c.above_floor_db.round(), c.shape))
            .collect();
        assert_eq!(
            summary,
            [
                (21, 30.0, Shape::Carrier),
                (11, 20.0, Shape::Carrier),
                (31, 3.0, Shape::Carrier)
            ]
        );
    }

    #[test]
    fn leakage_is_not_a_carrier_but_a_real_neighbour_is() {
        // 50 dB above the floor: leaks 22.6 dB above it.
        let strong = levels(50, &[(20, 1e5)]);
        assert!(strong[21].power > 100.0);
        assert_eq!(found(&strong), [(21, Shape::Carrier)]);
        // A neighbour as strong as the leakage doubles the power there (3 dB).
        let both = levels(50, &[(20, 1e5), (21, 200.0)]);
        assert_eq!(found(&both).len(), 2);
    }

    #[test]
    fn aliases_of_strong_carriers_are_recognised() {
        // Channel index 5 receives the alias of index 17, 2.4 MHz above.
        let mut l = levels(50, &[(17, 1e4)]);
        l[5].alias = Some(l[17].channel.frequency);
        l[5].power += 1e4 * db_to_power(-30.0);
        assert_eq!(found(&l), [(18, Shape::Carrier)]);
        // The same power without that explanation is a candidate.
        l[5].alias = None;
        assert_eq!(found(&l).len(), 2);
        // So is a signal well above what the alias can be.
        l[5].alias = Some(Frequency::from_hz(937_650_000));
        l[5].power *= 4.0;
        assert_eq!(found(&l).len(), 2);
    }

    #[test]
    fn wideband_signals_are_marked_at_their_edges_only() {
        let mut l = levels(60, &[]);
        for level in &mut l[20..45] {
            level.power = 8.0;
            level.boundary_powers = [8.0; 2];
        }
        l[20].boundary_powers[0] = 4.5;
        l[44].boundary_powers[1] = 4.5;
        let list = found(&l);
        assert!(list.iter().all(|&(_, shape)| shape == Shape::Broadband));
        // Inside, more than 1 MHz from the edge, it is the floor.
        assert!(!list.iter().any(|&(n, _)| (27..=39).contains(&n)));
        assert!(list.iter().any(|&(n, _)| n == 21));
        // A carrier on top of it still stands out.
        l[32].power = 40.0;
        l[32].boundary_powers = [14.0; 2];
        assert!(found(&l).contains(&(33, Shape::Carrier)));
    }

    #[test]
    fn adjacent_carriers_keep_their_shape() {
        // Three equal neighbours: the middle one has raised boundaries on both
        // sides, 2 * 0.186 = 0.37 of its power, still under the limit of 0.43.
        let l = levels(50, &[(20, 100.0), (21, 100.0), (22, 100.0)]);
        assert!(found(&l).iter().all(|&(_, s)| s == Shape::Carrier));
        assert_eq!(found(&l).len(), 3);
    }

    #[test]
    fn tones_are_marked() {
        let mut l = levels(50, &[]);
        l[20].power = 11.0;
        l[20].peak_share = 0.9;
        assert_eq!(found(&l), [(21, Shape::Tone)]);
    }

    #[test]
    fn silence_is_not_a_candidate() {
        let mut l = levels(20, &[]);
        for level in &mut l {
            level.power = 0.0;
        }
        assert!(found(&l).is_empty());
    }
}
