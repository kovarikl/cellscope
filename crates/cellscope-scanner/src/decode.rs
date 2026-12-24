//! From the baseband of one channel to the cells received on it.

use cellscope_gsm::bcch::{self, Block};
use cellscope_gsm::l2::BbisFrame;
use cellscope_gsm::rr::sch::Bsic;
use cellscope_gsm::rr::system_information::{
    SystemInformation, Type1, Type2, Type2bis, Type2ter, Type3, Type4,
};
use cellscope_gsm::sync::{Synchronization, cells, synchronise};
use cellscope_sdr::Sample;

/// The latest System Information of each parsed type.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Messages {
    /// Channels of the cell.
    pub type_1: Option<Type1>,
    /// Neighbours.
    pub type_2: Option<Type2>,
    /// More neighbours.
    pub type_2bis: Option<Type2bis>,
    /// Neighbours in other bands.
    pub type_2ter: Option<Type2ter>,
    /// Identity and parameters.
    pub type_3: Option<Type3>,
    /// Location area and parameters.
    pub type_4: Option<Type4>,
}

impl Messages {
    /// Stores a message. Types that are not parsed are dropped.
    pub fn insert(&mut self, message: SystemInformation) {
        match message {
            SystemInformation::Type1(si) => self.type_1 = Some(si),
            SystemInformation::Type2(si) => self.type_2 = Some(si),
            SystemInformation::Type2bis(si) => self.type_2bis = Some(si),
            SystemInformation::Type2ter(si) => self.type_2ter = Some(si),
            SystemInformation::Type3(si) => self.type_3 = Some(si),
            SystemInformation::Type4(si) => self.type_4 = Some(si),
            _ => {}
        }
    }

    /// Takes over every message that `newer` has.
    pub fn update(&mut self, newer: Self) {
        fn replace<T>(old: &mut Option<T>, new: Option<T>) {
            if new.is_some() {
                *old = new;
            }
        }
        replace(&mut self.type_1, newer.type_1);
        replace(&mut self.type_2, newer.type_2);
        replace(&mut self.type_2bis, newer.type_2bis);
        replace(&mut self.type_2ter, newer.type_2ter);
        replace(&mut self.type_3, newer.type_3);
        replace(&mut self.type_4, newer.type_4);
    }
}

/// One cell as received in one uninterrupted piece of a capture.
#[derive(Debug, Clone, PartialEq)]
pub struct Reception {
    /// Base station identity code.
    pub bsic: Bsic,
    /// Decoded synchronisation bursts.
    pub sync_bursts: u64,
    /// Mean frequency of the carrier relative to its nominal one, as seen by
    /// the receiver, whose own error is included.
    pub offset_hz: f64,
    /// Mean fit of the channel model to the synchronisation bursts, 0 to 1.
    pub fit: f64,
    /// BCCH blocks that lay completely inside the piece.
    pub blocks: u64,
    /// Those that passed the Fire code check.
    pub blocks_decoded: u64,
    /// Decoded blocks that were not a valid message.
    pub messages_rejected: u64,
    /// What the valid ones said.
    pub messages: Messages,
}

impl Reception {
    /// Evaluates the synchronisation bursts and blocks of one cell. `None` if
    /// they do not prove one: a single burst passes its parity check by chance
    /// once in some 2000 times ([`synchronise`]), so it takes a second one that
    /// continues the frame count, or a block that passes the 40 bit check.
    #[must_use]
    pub fn new(bursts: &[Synchronization], blocks: &[Block]) -> Option<Self> {
        let first = bursts.first()?;
        let decoded: Vec<_> = blocks.iter().filter_map(|b| b.octets.ok()).collect();
        if bursts.len() < 2 && decoded.is_empty() {
            return None;
        }
        let mut messages = Messages::default();
        let mut messages_rejected = 0;
        for octets in &decoded {
            let frame = BbisFrame::parse(octets).ok();
            match frame.and_then(|f| SystemInformation::parse(f.message).ok()) {
                Some(message) => messages.insert(message),
                None => messages_rejected += 1,
            }
        }
        let count: f64 = bursts.iter().map(|_| 1.0).sum();
        let mean = |f: fn(&Synchronization) -> f64| bursts.iter().map(f).sum::<f64>() / count;
        Some(Self {
            bsic: first.information.bsic,
            sync_bursts: bursts.len() as u64,
            offset_hz: mean(|s| s.offset_hz),
            fit: mean(|s| s.fit),
            blocks: blocks.len() as u64,
            blocks_decoded: decoded.len() as u64,
            messages_rejected,
            messages,
        })
    }
}

/// Finds and decodes all cells in an uninterrupted piece of baseband (see
/// [`cellscope_gsm::phy`]).
#[must_use]
pub fn receive(baseband: &[Sample]) -> Vec<Reception> {
    cells(&synchronise(baseband))
        .iter()
        .filter_map(|bursts| Reception::new(bursts, &bcch::receive(baseband, bursts)))
        .collect()
}
