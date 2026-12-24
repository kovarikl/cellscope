//! Collecting receptions into observations of cells.
//!
//! Nothing here knows about threads, sources or clocks: receptions and their
//! times go in, changed observations come out.
//!
//! A cell is recognised by its channel and identity code (BSIC). That is not
//! unique: two distant cells can share both. They are told apart if they are
//! received at the same time, or by their location area and cell identity.

use std::time::Duration;

use cellscope_gsm::rr::NeighbourList;
use cellscope_gsm::rr::identity::LocationArea;
use cellscope_gsm::rr::sch::Bsic;
use cellscope_gsm::{Arfcn, Band};

use crate::decode::{Messages, Reception};
use crate::plan::Channel;

/// Identifies a cell within one scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CellKey {
    /// Band that was scanned.
    pub band: Band,
    /// Channel of the BCCH carrier.
    pub arfcn: Arfcn,
    /// Base station identity code.
    pub bsic: Bsic,
    /// 0, or the number of cells with the same channel and code found before.
    pub index: u32,
}

/// Signal level of a channel. Uncalibrated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    /// Relative to the full scale of the receiver.
    pub dbfs: f64,
    /// Relative to the local noise floor.
    pub above_floor_db: f64,
}

/// How well a cell was received, over all receptions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Quality {
    /// Uninterrupted pieces of captures in which the cell was found.
    pub receptions: u64,
    /// Decoded synchronisation bursts.
    pub sync_bursts: u64,
    /// BCCH blocks received.
    pub blocks: u64,
    /// BCCH blocks that passed the Fire code check.
    pub blocks_decoded: u64,
    /// Decoded blocks that were not a valid message.
    pub messages_rejected: u64,
}

/// Everything known about one cell.
#[derive(Debug, Clone, PartialEq)]
pub struct CellObservation {
    /// Identifies the cell within the scan.
    pub key: CellKey,
    /// The channel with its nominal frequency.
    pub channel: Channel,
    /// Level of the channel when last surveyed. Two cells on one channel share
    /// it.
    pub level: Option<Level>,
    /// Frequency of the carrier relative to the nominal one in the last
    /// reception. Includes the error of the receiver.
    pub offset_hz: f64,
    /// Fit of the channel model in the last reception, 0 to 1.
    pub fit: f64,
    /// Decode statistics.
    pub quality: Quality,
    /// The latest message of each type.
    pub messages: Messages,
    /// Time of the first reception since the start of the scan.
    pub first_seen: Duration,
    /// Time of the last reception since the start of the scan.
    pub last_seen: Duration,
}

impl CellObservation {
    /// Country, network and location area, from type 3 or else type 4.
    #[must_use]
    pub fn location_area(&self) -> Option<LocationArea> {
        location_area(&self.messages)
    }

    /// Cell identity, from type 3. Unique within the location area.
    #[must_use]
    pub fn cell_identity(&self) -> Option<u16> {
        cell_identity(&self.messages)
    }

    /// Neighbours, if type 2 was received.
    #[must_use]
    pub fn neighbours(&self) -> Option<NeighbourList> {
        let Messages {
            type_2,
            type_2bis,
            type_2ter,
            ..
        } = &self.messages;
        let type_2 = type_2.as_ref()?;
        Some(NeighbourList::combine(
            type_2,
            type_2bis.as_ref(),
            type_2ter.as_ref(),
        ))
    }
}

fn location_area(messages: &Messages) -> Option<LocationArea> {
    let from_3 = messages.type_3.map(|si| si.location_area);
    from_3.or(messages.type_4.map(|si| si.location_area))
}

fn cell_identity(messages: &Messages) -> Option<u16> {
    messages.type_3.map(|si| si.cell_identity)
}

/// Number of identities that agree, or `None` if one differs. What only one
/// side knows does not count.
fn agreement(a: &Messages, b: &Messages) -> Option<u32> {
    fn compare<T: PartialEq>(a: Option<T>, b: Option<T>) -> Option<u32> {
        match (a, b) {
            (Some(a), Some(b)) if a == b => Some(1),
            (Some(_), Some(_)) => None,
            _ => Some(0),
        }
    }
    let area = compare(location_area(a), location_area(b))?;
    Some(area + compare(cell_identity(a), cell_identity(b))?)
}

/// What a reception did to the observations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The cell is new.
    Discovered(CellKey),
    /// The cell was known; its observation was updated.
    Updated(CellKey),
}

impl Change {
    /// The cell.
    #[must_use]
    pub const fn key(self) -> CellKey {
        match self {
            Self::Discovered(key) | Self::Updated(key) => key,
        }
    }
}

/// The circumstances shared by all receptions of one piece of capture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circumstances {
    /// Band that is scanned.
    pub band: Band,
    /// The channel.
    pub channel: Channel,
    /// Its level.
    pub level: Option<Level>,
    /// When, since the start of the scan.
    pub time: Duration,
}

/// The cells of a scan, in the order of discovery.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cells {
    list: Vec<CellObservation>,
}

impl Cells {
    /// No cells yet.
    #[must_use]
    pub const fn new() -> Self {
        Self { list: Vec::new() }
    }

    /// The observations, in the order of discovery.
    #[must_use]
    pub fn list(&self) -> &[CellObservation] {
        &self.list
    }

    /// The observation of one cell.
    #[must_use]
    pub fn get(&self, key: CellKey) -> Option<&CellObservation> {
        self.list.iter().find(|cell| cell.key == key)
    }

    /// Adds the receptions from one uninterrupted piece of capture of one
    /// channel. They are different cells, even if they share the identity code.
    pub fn observe(&mut self, at: &Circumstances, receptions: Vec<Reception>) -> Vec<Change> {
        let mut receptions = receptions;
        // Those that say who they are choose first.
        receptions.sort_by_key(|r| {
            cell_identity(&r.messages).is_none() && location_area(&r.messages).is_none()
        });
        let mut changes: Vec<Change> = Vec::with_capacity(receptions.len());
        for reception in receptions {
            let same_code = |cell: &CellObservation| {
                let key = cell.key;
                (key.band, key.arfcn, key.bsic) == (at.band, at.channel.arfcn, reception.bsic)
            };
            let taken = |key: CellKey| changes.iter().any(|change| change.key() == key);
            // The best agreement, and among equals the first.
            let known = self
                .list
                .iter()
                .enumerate()
                .filter(|(_, cell)| same_code(cell) && !taken(cell.key))
                .filter_map(|(i, cell)| Some((i, agreement(&cell.messages, &reception.messages)?)))
                .min_by_key(|&(_, agreement)| core::cmp::Reverse(agreement));
            let change = if let Some(cell) = known.and_then(|(i, _)| self.list.get_mut(i)) {
                update(cell, at, reception);
                Change::Updated(cell.key)
            } else {
                let index = self.list.iter().filter(|cell| same_code(cell)).count();
                let key = CellKey {
                    band: at.band,
                    arfcn: at.channel.arfcn,
                    bsic: reception.bsic,
                    index: u32::try_from(index).unwrap_or(u32::MAX),
                };
                let mut cell = CellObservation {
                    key,
                    channel: at.channel,
                    level: None,
                    offset_hz: 0.0,
                    fit: 0.0,
                    quality: Quality::default(),
                    messages: Messages::default(),
                    first_seen: at.time,
                    last_seen: at.time,
                };
                update(&mut cell, at, reception);
                self.list.push(cell);
                Change::Discovered(key)
            };
            changes.push(change);
        }
        changes
    }
}

fn update(cell: &mut CellObservation, at: &Circumstances, reception: Reception) {
    cell.level = at.level.or(cell.level);
    cell.offset_hz = reception.offset_hz;
    cell.fit = reception.fit;
    cell.last_seen = at.time;
    cell.messages.update(reception.messages);
    let quality = &mut cell.quality;
    quality.receptions += 1;
    quality.sync_bursts += reception.sync_bursts;
    quality.blocks += reception.blocks;
    quality.blocks_decoded += reception.blocks_decoded;
    quality.messages_rejected += reception.messages_rejected;
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellscope_gsm::FrameNumber;
    use cellscope_gsm::bcch::Block;
    use cellscope_gsm::coding::bcch::{FireCodeError, OCTETS};
    use cellscope_gsm::rr::sch::SchInformation;
    use cellscope_gsm::sync::Synchronization;

    type Octets = [u8; OCTETS];

    /// Invented: a cell of a test network (GSM-LAI-HAND-1).
    fn type_3(cell_identity: u16) -> Octets {
        let mut octets = [0x2b; OCTETS];
        octets[..19].copy_from_slice(&[
            0x49, 0x06, 0x1b, 0, 0, 0x00, 0xf1, 0x10, 0x00, 0x01, 0x40, 0x03, 0x0a, 0x28, 0x65,
            0x08, 0x79, 0x00, 0x00,
        ]);
        octets[3..5].copy_from_slice(&cell_identity.to_be_bytes());
        octets
    }

    /// Invented: location area `lac` of the same network.
    fn type_4(lac: u16) -> Octets {
        let mut octets = [0x2b; OCTETS];
        octets[..13].copy_from_slice(&[
            0x31, 0x06, 0x1c, 0x00, 0xf1, 0x10, 0, 0, 0x65, 0x08, 0x79, 0x00, 0x00,
        ]);
        octets[6..8].copy_from_slice(&lac.to_be_bytes());
        octets
    }

    fn burst(bsic: u8, offset_hz: f64) -> Synchronization {
        Synchronization {
            information: SchInformation {
                bsic: Bsic::new(bsic).unwrap(),
                frame_number: FrameNumber::new(1).unwrap(),
            },
            start: 0.0,
            offset_hz,
            fit: 0.9,
        }
    }

    fn block(octets: Result<Octets, FireCodeError>) -> Block {
        Block {
            frame_number: FrameNumber::new(2).unwrap(),
            start: 0.0,
            fit: 0.9,
            octets,
        }
    }

    fn reception(bsic: u8, blocks: &[Octets]) -> Reception {
        let blocks: Vec<Block> = blocks.iter().map(|&o| block(Ok(o))).collect();
        Reception::new(&[burst(bsic, 100.0), burst(bsic, 200.0)], &blocks).unwrap()
    }

    fn at(arfcn: u16, seconds: u64) -> Circumstances {
        let arfcn = Arfcn::new(arfcn).unwrap();
        Circumstances {
            band: Band::EGsm900,
            channel: Channel {
                arfcn,
                frequency: Band::EGsm900.downlink(arfcn).unwrap(),
            },
            level: None,
            time: Duration::from_secs(seconds),
        }
    }

    #[test]
    fn a_cell_needs_two_bursts_or_a_block() {
        let failed = block(Err(FireCodeError));
        assert_eq!(Reception::new(&[], &[]), None);
        assert_eq!(Reception::new(&[burst(1, 0.0)], &[failed]), None);
        assert!(Reception::new(&[burst(1, 0.0); 2], &[]).is_some());
        assert!(Reception::new(&[burst(1, 0.0)], &[block(Ok(type_3(1)))]).is_some());
    }

    #[test]
    fn receptions_are_counted_and_errors_do_not_stop() {
        let not_a_frame = [0; OCTETS];
        let mut other_protocol = type_3(1);
        other_protocol[1] = 0x05;
        let blocks = [
            block(Err(FireCodeError)),
            block(Ok(not_a_frame)),
            block(Ok(other_protocol)),
            block(Ok(type_3(7))),
        ];
        let received = Reception::new(&[burst(9, 100.0), burst(9, 200.0)], &blocks).unwrap();
        assert!((received.offset_hz - 150.0).abs() < 1e-9);
        assert_eq!((received.blocks, received.blocks_decoded), (4, 3));
        assert_eq!(received.messages_rejected, 2);

        let mut cells = Cells::new();
        let first = cells.observe(&at(10, 1), vec![received.clone()]);
        let key = first[0].key();
        assert_eq!(first, [Change::Discovered(key)]);
        let level = Level {
            dbfs: -30.0,
            above_floor_db: 12.0,
        };
        let second = Circumstances {
            level: Some(level),
            ..at(10, 5)
        };
        assert_eq!(
            cells.observe(&second, vec![received]),
            [Change::Updated(key)]
        );
        let cell = cells.get(key).unwrap();
        assert_eq!(cell.cell_identity(), Some(7));
        assert_eq!(cell.level, Some(level));
        assert_eq!(cell.first_seen, Duration::from_secs(1));
        assert_eq!(cell.last_seen, Duration::from_secs(5));
        let expected = Quality {
            receptions: 2,
            sync_bursts: 4,
            blocks: 8,
            blocks_decoded: 6,
            messages_rejected: 4,
        };
        assert_eq!(cell.quality, expected);
        // A survey without a level does not erase the last one.
        cells.observe(&at(10, 6), vec![reception(9, &[])]);
        assert_eq!(cells.get(key).unwrap().level, Some(level));
        assert_eq!(cells.get(key).unwrap().cell_identity(), Some(7));
    }

    #[test]
    fn channels_and_codes_separate_cells() {
        let mut cells = Cells::new();
        for (arfcn, bsic) in [(10, 1), (10, 2), (11, 1)] {
            let change = cells.observe(&at(arfcn, 0), vec![reception(bsic, &[])]);
            assert!(matches!(change[..], [Change::Discovered(_)]));
        }
        assert_eq!(cells.list().len(), 3);
        assert!(cells.list().iter().all(|cell| cell.key.index == 0));
    }

    #[test]
    fn messages_are_completed_over_time() {
        let mut cells = Cells::new();
        let key = cells.observe(&at(10, 0), vec![reception(1, &[])])[0].key();
        assert_eq!(cells.get(key).unwrap().location_area(), None);
        assert_eq!(cells.get(key).unwrap().neighbours(), None);
        cells.observe(&at(10, 1), vec![reception(1, &[type_4(1)])]);
        let area = cells.get(key).unwrap().location_area().unwrap();
        assert_eq!((area.mnc.to_string(), area.lac), ("01".into(), 1));
        cells.observe(&at(10, 2), vec![reception(1, &[type_3(7)])]);
        assert_eq!(cells.get(key).unwrap().cell_identity(), Some(7));
        assert_eq!(cells.list().len(), 1);
    }

    #[test]
    fn cells_with_the_same_code_are_told_apart_by_identity() {
        let mut cells = Cells::new();
        let first = cells.observe(&at(10, 0), vec![reception(1, &[type_3(7)])])[0].key();
        let second = cells.observe(&at(10, 1), vec![reception(1, &[type_3(8)])]);
        assert!(matches!(second[..], [Change::Discovered(key)] if key.index == 1));
        let second = second[0].key();
        // Also by the location area alone; type 3 above has area 1.
        let third = cells.observe(&at(10, 2), vec![reception(1, &[type_4(2)])]);
        assert!(matches!(third[..], [Change::Discovered(key)] if key.index == 2));
        let again =
            |cells: &mut Cells, ci| cells.observe(&at(10, 3), vec![reception(1, &[type_3(ci)])])[0];
        assert_eq!(again(&mut cells, 8), Change::Updated(second));
        assert_eq!(again(&mut cells, 7), Change::Updated(first));
        assert_eq!(cells.list().len(), 3);
    }

    #[test]
    fn simultaneous_cells_with_the_same_code_stay_apart() {
        let mut cells = Cells::new();
        let both = cells.observe(&at(10, 0), vec![reception(1, &[]), reception(1, &[])]);
        assert_eq!(both.len(), 2);
        assert_ne!(both[0].key(), both[1].key());
        // The one without an identity must not take the place of the other.
        let anonymous_first = vec![reception(1, &[]), reception(1, &[type_3(8)])];
        cells.observe(&at(10, 1), anonymous_first.clone());
        let changes = cells.observe(&at(10, 2), anonymous_first);
        assert_eq!(cells.list().len(), 2);
        assert_eq!(changes[0], Change::Updated(both[0].key()));
        assert_eq!(cells.list()[0].cell_identity(), Some(8));
        assert_eq!(cells.list()[1].cell_identity(), None);
    }
}
