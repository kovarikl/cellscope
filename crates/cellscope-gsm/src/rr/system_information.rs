//! System Information messages on the BCCH (TS 44.018 V19.0.0 §9.1.31 to
//! §9.1.36): what a cell says about itself and its neighbours.
//!
//! Types 1, 2, 2bis, 2ter, 3 and 4 are parsed. Other messages are recognised by
//! their type and not looked into. Not parsed in the six types: the rest octets,
//! and the description of the cell broadcast channel in type 4.
//!
//! A mobile station ignores a message with a reserved value in a mandatory
//! element (§8.1, §8.5). Here, reserved values of parameters that do not affect
//! the rest are passed on, so that one odd parameter does not hide a cell.
//! Values without which an element cannot be decoded are errors.

use core::fmt;

use super::frequency_list::{FormatBits, FrequencyList, FrequencyListError};
use super::identity::{LocationArea, LocationAreaError};
use super::message_type::MessageType;

/// Protocol discriminator of radio resource management.
///
/// UNVERIFIED against the specification: TS 44.018 V19.0.0 §10.2 refers to
/// TS 24.007, which is not in `docs/standards/register.md`. Wireshark and all
/// received messages agree with it (GSM-SI-WS-1 and GSM-SI-REC-1 in
/// `docs/testing/validation.md`).
const RADIO_RESOURCE: u8 = 0b0110;

/// A message received on the BCCH.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SystemInformation {
    /// Type 1: the channels of the cell.
    Type1(Type1),
    /// Type 2: neighbours.
    Type2(Type2),
    /// Type 2bis: more neighbours.
    Type2bis(Type2bis),
    /// Type 2ter: neighbours in other bands.
    Type2ter(Type2ter),
    /// Type 3: identity and parameters.
    Type3(Type3),
    /// Type 4: location area and parameters.
    Type4(Type4),
    /// Any other message. Its content is ignored.
    Other(MessageType),
}

/// System Information type 1 (§9.1.31).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Type1 {
    /// The channels that the cell uses, its cell allocation (§10.5.2.1b).
    pub cell_channels: FrequencyList,
    /// Access parameters.
    pub access: AccessParameters,
}

/// System Information type 2 (§9.1.32).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Type2 {
    /// BCCH carriers of neighbour cells.
    pub neighbours: Neighbours,
    /// Network colour codes that may be reported.
    pub ncc_permitted: NccPermitted,
    /// Access parameters.
    pub access: AccessParameters,
}

/// System Information type 2bis (§9.1.33).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Type2bis {
    /// More BCCH carriers of neighbour cells.
    pub neighbours: Neighbours,
    /// Access parameters.
    pub access: AccessParameters,
}

/// System Information type 2ter (§9.1.34).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Type2ter {
    /// More BCCH carriers of neighbour cells (§10.5.2.22a).
    pub frequencies: FrequencyList,
    /// BCCH allocation sequence number indication, 0 or 1.
    pub ba_ind: u8,
    /// Multiband reporting parameter, 0 to 3 (meaning: TS 45.008).
    pub multiband_reporting: u8,
}

/// System Information type 3 (§9.1.35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Type3 {
    /// Cell identity, unique within the location area (TS 24.008 V19.5.0
    /// §10.5.1.1).
    pub cell_identity: u16,
    /// Country, network and location area.
    pub location_area: LocationArea,
    /// Organisation of the common control channels.
    pub control_channel: ControlChannel,
    /// Cell options.
    pub options: CellOptions,
    /// Cell selection parameters.
    pub selection: CellSelection,
    /// Access parameters.
    pub access: AccessParameters,
}

/// System Information type 4 (§9.1.36), its mandatory part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Type4 {
    /// Country, network and location area.
    pub location_area: LocationArea,
    /// Cell selection parameters.
    pub selection: CellSelection,
    /// Access parameters.
    pub access: AccessParameters,
}

/// Neighbour Cell Description (§10.5.2.22).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Neighbours {
    /// BCCH carriers to be monitored.
    pub frequencies: FrequencyList,
    /// EXT-IND: this is only a part of the list; types 2 and 2bis both carry
    /// some.
    pub partial: bool,
    /// BCCH allocation sequence number indication, 0 or 1.
    pub ba_ind: u8,
}

/// NCC Permitted (§10.5.2.27): a bit map, bit 1 for network colour code 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct NccPermitted(pub u8);

impl NccPermitted {
    /// Whether carriers with this network colour code, 0 to 7, are permitted
    /// for monitoring.
    #[must_use]
    pub const fn permits(self, ncc: u8) -> bool {
        ncc < 8 && self.0 >> ncc & 1 == 1
    }
}

/// Use of the basic physical channels for the CCCH: CCCH-CONF (table
/// 10.5.2.11.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum CcchConfiguration {
    /// One basic physical channel, combined with SDCCHs.
    Combined,
    /// This many basic physical channels, 1 to 4, not combined with SDCCHs.
    Separate(u8),
    /// A reserved value: 3, 5 or 7.
    Reserved(u8),
}

/// Control Channel Description (§10.5.2.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct ControlChannel {
    /// MSCR: the switching centre is of release 99 or later.
    pub msc_release_99: bool,
    /// ATT: mobile stations shall attach and detach.
    pub attach_detach: bool,
    /// BS-AG-BLKS-RES: blocks reserved for access grant, 0 to 7. Above 2 it is
    /// reserved in the combined configuration.
    pub access_grant_blocks: u8,
    /// CCCH-CONF.
    pub ccch: CcchConfiguration,
    /// SI22IND: type 22 is broadcast.
    pub type_22_broadcast: bool,
    /// CBQ3: cell bar qualify 3, 0 to 3 (table 10.5.2.11.1).
    pub cell_bar_qualify_3: u8,
    /// BS-PA-MFRMS: paging period in multiframes, 2 to 9.
    pub paging_period_multiframes: u8,
    /// T3212: period of location updating in units of 6 minutes, or `None` if
    /// there is no periodic updating.
    pub periodic_update_decihours: Option<u8>,
}

/// Use of discontinuous transmission by mobile stations (table 10.5.2.3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum UplinkDtx {
    /// They may use it.
    Allowed,
    /// They shall use it.
    Required,
    /// They shall not use it.
    Forbidden,
    /// The value 11, not in the table.
    Reserved,
}

/// Cell Options (BCCH) (§10.5.2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct CellOptions {
    /// DN-IND: the network maps some ARFCNs dynamically.
    pub dynamic_arfcn_mapping: bool,
    /// PWRC: power control indicator.
    pub power_control: bool,
    /// DTX indicator.
    pub uplink_dtx: UplinkDtx,
    /// RADIO-LINK-TIMEOUT: 4 to 64 in steps of 4.
    pub radio_link_timeout: u8,
}

/// Cell Selection Parameters (§10.5.2.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct CellSelection {
    /// CELL-RESELECT-HYSTERESIS in dB: 0 to 14 in steps of 2.
    pub reselect_hysteresis_db: u8,
    /// MS-TXPWR-MAX-CCH: power control level, 0 to 31 (TS 45.005).
    pub ms_txpwr_max_cch: u8,
    /// ACS: in type 3, types 16 and 17 are broadcast; in type 4, the
    /// reselection parameters are in type 7 or 8.
    pub additional_reselection: bool,
    /// NECI: new establishment causes are supported.
    pub new_establishment_causes: bool,
    /// RXLEV-ACCESS-MIN: least level for access, 0 to 63 (scale: TS 45.008).
    pub rxlev_access_min: u8,
}

/// RACH Control Parameters (§10.5.2.29).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct AccessParameters {
    /// Greatest number of retransmissions: 1, 2, 4 or 7.
    pub max_retransmissions: u8,
    /// Tx-integer: number of slots to spread the transmission, 3 to 50.
    pub spread_slots: u8,
    /// `CELL_BAR_ACCESS`: the cell is barred.
    pub cell_barred: bool,
    /// RE: call re-establishment is allowed (a 0 on the air).
    pub reestablishment_allowed: bool,
    /// EC: emergency calls are allowed for all (a 0 on the air). If not, only
    /// for access classes 11 to 15.
    pub emergency_calls_allowed: bool,
    /// AC: bit N is set if access class N, 0 to 9 or 11 to 15, is barred. Bit
    /// 10 is always 0.
    pub barred_classes: u16,
}

/// A message on the BCCH cannot be parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemInformationError {
    /// The message ends before its last mandatory element (rest octets not
    /// counted).
    Truncated,
    /// The protocol discriminator is not that of radio resource management.
    ProtocolDiscriminator(u8),
    /// The skip indicator is not 0; the message is to be ignored (§10.3.1).
    SkipIndicator(u8),
    /// The location area identification is wrong.
    LocationArea(LocationAreaError),
    /// A frequency list is wrong.
    FrequencyList(FrequencyListError),
}

impl fmt::Display for SystemInformationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("the message is truncated"),
            Self::ProtocolDiscriminator(value) => {
                write!(f, "protocol discriminator {value} is not radio resource")
            }
            Self::SkipIndicator(value) => write!(f, "the skip indicator is {value}"),
            Self::LocationArea(error) => error.fmt(f),
            Self::FrequencyList(error) => error.fmt(f),
        }
    }
}

impl core::error::Error for SystemInformationError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::LocationArea(error) => Some(error),
            Self::FrequencyList(error) => Some(error),
            _ => None,
        }
    }
}

impl From<LocationAreaError> for SystemInformationError {
    fn from(error: LocationAreaError) -> Self {
        Self::LocationArea(error)
    }
}

impl From<FrequencyListError> for SystemInformationError {
    fn from(error: FrequencyListError) -> Self {
        Self::FrequencyList(error)
    }
}

impl SystemInformation {
    /// Parses a layer 3 message from the BCCH, without the L2 pseudo length
    /// ([`crate::l2::BbisFrame::message`]). Bit 8 is the most significant bit
    /// of each octet.
    ///
    /// Rest octets may be missing; they are not looked at.
    ///
    /// ```
    /// use cellscope_gsm::l2::BbisFrame;
    /// use cellscope_gsm::rr::SystemInformation;
    ///
    /// // Invented: cell 0x1234 of a test network.
    /// let block = [
    ///     0x49, 0x06, 0x1b, 0x12, 0x34, 0x00, 0xf1, 0x10, 0x00, 0x01, 0x40, 0x03,
    ///     0x0a, 0x28, 0x65, 0x08, 0x79, 0x00, 0x00, 0x2b, 0x2b, 0x2b, 0x2b,
    /// ];
    /// let frame = BbisFrame::parse(&block)?;
    /// let SystemInformation::Type3(cell) = SystemInformation::parse(frame.message)? else {
    ///     unreachable!("message type 0x1b");
    /// };
    /// assert_eq!(cell.cell_identity, 0x1234);
    /// assert_eq!(cell.location_area.mcc.to_string(), "001");
    /// assert_eq!(cell.location_area.mnc.to_string(), "01");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// If the message does not belong to radio resource management, is
    /// truncated, or has a value that cannot be decoded.
    pub fn parse(message: &[u8]) -> Result<Self, SystemInformationError> {
        let mut elements = Elements(message);
        let [discriminator, message_type] = elements.take()?;
        if discriminator & 0xF != RADIO_RESOURCE {
            let value = discriminator & 0xF;
            return Err(SystemInformationError::ProtocolDiscriminator(value));
        }
        if discriminator >> 4 != 0 {
            return Err(SystemInformationError::SkipIndicator(discriminator >> 4));
        }
        // Struct fields are evaluated in the order written: that of the tables
        // in §9.1.31 to §9.1.36.
        Ok(match MessageType::from_octet(message_type) {
            MessageType::SystemInformation1 => Self::Type1(Type1 {
                cell_channels: FrequencyList::parse(elements.take()?, FormatBits::WithBit127)?,
                access: AccessParameters::parse(elements.take()?),
            }),
            MessageType::SystemInformation2 => Self::Type2(Type2 {
                neighbours: Neighbours::parse(elements.take()?)?,
                ncc_permitted: NccPermitted(elements.octet()?),
                access: AccessParameters::parse(elements.take()?),
            }),
            MessageType::SystemInformation2bis => Self::Type2bis(Type2bis {
                neighbours: Neighbours::parse(elements.take()?)?,
                access: AccessParameters::parse(elements.take()?),
            }),
            MessageType::SystemInformation2ter => {
                Self::Type2ter(Type2ter::parse(elements.take()?)?)
            }
            MessageType::SystemInformation3 => Self::Type3(Type3 {
                cell_identity: u16::from_be_bytes(elements.take()?),
                location_area: LocationArea::parse(elements.take()?)?,
                control_channel: ControlChannel::parse(elements.take()?),
                options: CellOptions::parse(elements.octet()?),
                selection: CellSelection::parse(elements.take()?),
                access: AccessParameters::parse(elements.take()?),
            }),
            MessageType::SystemInformation4 => Self::Type4(Type4 {
                location_area: LocationArea::parse(elements.take()?)?,
                selection: CellSelection::parse(elements.take()?),
                access: AccessParameters::parse(elements.take()?),
            }),
            other => Self::Other(other),
        })
    }
}

/// The part of a message not yet parsed.
struct Elements<'a>(&'a [u8]);

impl Elements<'_> {
    /// The next `N` octets.
    fn take<const N: usize>(&mut self) -> Result<[u8; N], SystemInformationError> {
        let (element, rest) = self
            .0
            .split_first_chunk()
            .ok_or(SystemInformationError::Truncated)?;
        self.0 = rest;
        Ok(*element)
    }

    fn octet(&mut self) -> Result<u8, SystemInformationError> {
        self.take().map(|[octet]| octet)
    }
}

/// Bit `number` of an octet, 8 (most significant) to 1.
const fn bit(octet: u8, number: u8) -> bool {
    octet >> (number - 1) & 1 == 1
}

impl Neighbours {
    /// Figure 10.5.2.22.1.
    fn parse(octets: [u8; 16]) -> Result<Self, FrequencyListError> {
        Ok(Self {
            frequencies: FrequencyList::parse(octets, FormatBits::WithBit127)?,
            partial: bit(octets[0], 6),
            ba_ind: octets[0] >> 4 & 1,
        })
    }
}

impl Type2ter {
    /// Figure 10.5.2.22a.1.
    fn parse(octets: [u8; 16]) -> Result<Self, FrequencyListError> {
        Ok(Self {
            frequencies: FrequencyList::parse(octets, FormatBits::WithoutBit127)?,
            ba_ind: octets[0] >> 4 & 1,
            multiband_reporting: octets[0] >> 5 & 0b11,
        })
    }
}

impl ControlChannel {
    /// Figure 10.5.2.11.1.
    const fn parse([second, third, t3212]: [u8; 3]) -> Self {
        Self {
            msc_release_99: bit(second, 8),
            attach_detach: bit(second, 7),
            access_grant_blocks: second >> 3 & 0b111,
            ccch: match second & 0b111 {
                0b000 => CcchConfiguration::Separate(1),
                0b001 => CcchConfiguration::Combined,
                0b010 => CcchConfiguration::Separate(2),
                0b100 => CcchConfiguration::Separate(3),
                0b110 => CcchConfiguration::Separate(4),
                reserved => CcchConfiguration::Reserved(reserved),
            },
            type_22_broadcast: bit(third, 8),
            cell_bar_qualify_3: third >> 5 & 0b11,
            paging_period_multiframes: (third & 0b111) + 2,
            periodic_update_decihours: if t3212 == 0 { None } else { Some(t3212) },
        }
    }
}

impl CellOptions {
    /// Table 10.5.2.3.1.
    const fn parse(octet: u8) -> Self {
        Self {
            dynamic_arfcn_mapping: bit(octet, 8),
            power_control: bit(octet, 7),
            uplink_dtx: match octet >> 4 & 0b11 {
                0b00 => UplinkDtx::Allowed,
                0b01 => UplinkDtx::Required,
                0b10 => UplinkDtx::Forbidden,
                _ => UplinkDtx::Reserved,
            },
            radio_link_timeout: 4 * (octet & 0xF) + 4,
        }
    }
}

impl CellSelection {
    /// Figure 10.5.2.4.1.
    const fn parse([second, third]: [u8; 2]) -> Self {
        Self {
            reselect_hysteresis_db: 2 * (second >> 5),
            ms_txpwr_max_cch: second & 0b1_1111,
            additional_reselection: bit(third, 8),
            new_establishment_causes: bit(third, 7),
            rxlev_access_min: third & 0b11_1111,
        }
    }
}

impl AccessParameters {
    /// Figure and table 10.5.2.29.1.
    const fn parse([second, third, fourth]: [u8; 3]) -> Self {
        Self {
            max_retransmissions: match second >> 6 {
                0b00 => 1,
                0b01 => 2,
                0b10 => 4,
                _ => 7,
            },
            spread_slots: match second >> 2 & 0xF {
                value @ 0..=9 => value + 3,
                10 => 14,
                11 => 16,
                12 => 20,
                13 => 25,
                14 => 32,
                _ => 50,
            },
            cell_barred: bit(second, 2),
            reestablishment_allowed: !bit(second, 1),
            // Bit 3 of octet 3, in the place of access class 10.
            emergency_calls_allowed: !bit(third, 3),
            barred_classes: u16::from_be_bytes([third & !0b100, fourth]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NccPermitted;

    /// §10.5.2.27: bit N stands for network colour code N - 1.
    #[test]
    fn permitted_colour_codes_follow_the_bit_numbers() {
        let permitted = |octet| {
            (0..=u8::MAX)
                .filter(|&ncc| NccPermitted(octet).permits(ncc))
                .collect::<Vec<_>>()
        };
        assert_eq!(permitted(0b0000_0010), [1]);
        assert_eq!(permitted(0b1000_0001), [0, 7]);
        assert_eq!(permitted(0), []);
    }
}
