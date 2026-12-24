//! The neighbour list of a cell, put together from System Information types 2,
//! 2bis and 2ter (TS 44.018 V19.0.0 §3.2.2.1, §10.5.2.22 and §10.5.2.22a).

use super::system_information::{Type2, Type2bis, Type2ter};
use crate::band::Arfcn;

/// The BCCH carriers that a cell tells mobile stations to monitor, its
/// BA (BCCH allocation).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct NeighbourList {
    /// The channels, ascending, each once. As in
    /// [`FrequencyList`](super::frequency_list::FrequencyList), the band of 512
    /// to 810 is not known.
    pub arfcns: Vec<Arfcn>,
    /// Types 2 and 2bis are complete: type 2 carries the whole list, or the
    /// matching type 2bis was given.
    ///
    /// Type 2ter can still be missing. Whether a cell sends it is told in the
    /// rest octets of type 3, which are not parsed.
    pub complete: bool,
}

impl NeighbourList {
    /// Combines the latest messages of one cell.
    ///
    /// Type 2 is the base. Type 2bis is sent if and only if EXT-IND says that
    /// type 2 is a part (§3.2.2.1), so it is left out otherwise. Messages with
    /// another BA-IND describe another BA (§10.5.2.22) and are left out too.
    #[must_use]
    pub fn combine(
        type_2: &Type2,
        type_2bis: Option<&Type2bis>,
        type_2ter: Option<&Type2ter>,
    ) -> Self {
        let base = &type_2.neighbours;
        let second = type_2bis
            .map(|si| &si.neighbours)
            .filter(|part| base.partial && part.partial && part.ba_ind == base.ba_ind);
        let third = type_2ter.filter(|si| si.ba_ind == base.ba_ind);
        let mut arfcns = base.frequencies.arfcns().to_vec();
        arfcns.extend(second.iter().flat_map(|part| part.frequencies.arfcns()));
        arfcns.extend(third.iter().flat_map(|si| si.frequencies.arfcns()));
        arfcns.sort_unstable();
        arfcns.dedup();
        Self {
            arfcns,
            complete: !base.partial || second.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::l2::BbisFrame;
    use crate::rr::SystemInformation;

    fn parse(hex: &str) -> SystemInformation {
        let octet = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
        let block: Vec<u8> = (0..46).step_by(2).map(octet).collect();
        SystemInformation::parse(BbisFrame::parse(&block).unwrap().message).unwrap()
    }

    // Invented messages of GSM-SI-WS-1 with the fields that Wireshark shows.
    /// EXT-IND 1, BA-IND 0, ARFCN 610.
    const TYPE_2_PART: &str = "59061aab310000000000000000000000000000b56a659a";
    /// EXT-IND 0, BA-IND 0, ARFCN 922 and 943.
    const TYPE_2_WHOLE: &str = "59061a8dcd15000000000000000000000000005feac13f";
    /// EXT-IND 1, BA-IND 0, 32 channels from 1 to 123.
    const TYPE_2BIS: &str = "550602248580025100209a0a484c02405141276880562b";
    /// BA-IND 0, 27 channels from 398 to 497.
    const TYPE_2TER: &str = "490603cec70011c4009145c2018814289190002b2b2b2b";
    /// BA-IND 1.
    const TYPE_2TER_OTHER: &str = "490603505da846f06313fff9a01fe8419521fe2b2b2b2b";

    fn combine(two: &str, bis: Option<&str>, ter: Option<&str>) -> (Vec<u16>, bool) {
        let SystemInformation::Type2(two) = parse(two) else {
            unreachable!("type 2");
        };
        let bis = bis.map(parse).map(|si| match si {
            SystemInformation::Type2bis(si) => si,
            _ => unreachable!("type 2bis"),
        });
        let ter = ter.map(parse).map(|si| match si {
            SystemInformation::Type2ter(si) => si,
            _ => unreachable!("type 2ter"),
        });
        let list = NeighbourList::combine(&two, bis.as_ref(), ter.as_ref());
        (list.arfcns.iter().map(|a| a.get()).collect(), list.complete)
    }

    #[test]
    fn parts_of_the_same_allocation_are_joined() {
        let (whole, complete) = combine(TYPE_2_PART, Some(TYPE_2BIS), Some(TYPE_2TER));
        assert!(complete);
        assert_eq!(whole.len(), 32 + 27 + 1);
        assert_eq!((whole[0], whole[31], whole[32]), (1, 123, 398));
        assert_eq!((whole[58], whole[59]), (497, 610));
    }

    #[test]
    fn a_missing_part_is_told() {
        assert_eq!(combine(TYPE_2_PART, None, None), (vec![610], false));
        let (with_ter, complete) = combine(TYPE_2_PART, None, Some(TYPE_2TER));
        assert_eq!((with_ter.len(), complete), (28, false));
    }

    #[test]
    fn parts_that_do_not_belong_are_left_out() {
        // Type 2 is the whole list, so a type 2bis is a leftover.
        let whole = (vec![922, 943], true);
        assert_eq!(combine(TYPE_2_WHOLE, Some(TYPE_2BIS), None), whole);
        // Another BA-IND.
        assert_eq!(combine(TYPE_2_WHOLE, None, Some(TYPE_2TER_OTHER)), whole);
        // EXT-IND 1 and BA-IND 1: bit 5 of the first octet of the list set.
        let mut other = TYPE_2BIS.to_owned();
        other.replace_range(6..8, "34");
        assert_eq!(combine(TYPE_2_PART, Some(&other), None), (vec![610], false));
    }
}
