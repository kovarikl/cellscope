//! System Information against Wireshark, and against malformed input.

#![allow(clippy::panic, clippy::unwrap_used, reason = "test code")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cellscope_gsm::l2::BbisFrame;
use cellscope_gsm::rr::frequency_list::{FrequencyList, FrequencyListFormat};
use cellscope_gsm::rr::identity::LocationArea;
use cellscope_gsm::rr::system_information::{
    AccessParameters, CcchConfiguration, CellSelection, Neighbours, SystemInformationError,
    UplinkDtx,
};
use cellscope_gsm::rr::{MessageType, SystemInformation};

type Fields = BTreeMap<&'static str, String>;

fn parse(block: &[u8]) -> Result<SystemInformation, SystemInformationError> {
    SystemInformation::parse(BbisFrame::parse(block).unwrap().message)
}

fn flag(value: bool) -> String {
    u8::from(value).to_string()
}

fn put_list(fields: &mut Fields, list: &FrequencyList) {
    let format = match list.format() {
        FrequencyListFormat::BitMap0 => "bit_map_0",
        FrequencyListFormat::Range1024 => "1024_range",
        FrequencyListFormat::Range512 => "512_range",
        FrequencyListFormat::Range256 => "256_range",
        FrequencyListFormat::Range128 => "128_range",
        FrequencyListFormat::VariableBitMap => "variable_bit_map",
    };
    fields.insert("format", format.into());
    let arfcns: Vec<_> = list.arfcns().iter().map(ToString::to_string).collect();
    fields.insert("arfcns", arfcns.join(","));
}

fn put_neighbours(fields: &mut Fields, neighbours: &Neighbours) {
    put_list(fields, &neighbours.frequencies);
    fields.insert("ext", flag(neighbours.partial));
    fields.insert("ba", neighbours.ba_ind.to_string());
}

fn put_area(fields: &mut Fields, area: &LocationArea) {
    fields.insert("mcc", area.mcc.to_string());
    fields.insert("mnc", area.mnc.to_string());
    fields.insert("lac", area.lac.to_string());
}

fn put_selection(fields: &mut Fields, selection: &CellSelection) {
    let steps = f64::from(selection.reselect_hysteresis_db) / 2.0;
    fields.insert("hysteresis_steps", steps.to_string());
    fields.insert("txpwr", selection.ms_txpwr_max_cch.to_string());
    fields.insert("acs", flag(selection.additional_reselection));
    fields.insert("neci", flag(selection.new_establishment_causes));
    fields.insert("rxlev", selection.rxlev_access_min.to_string());
}

fn put_access(fields: &mut Fields, access: &AccessParameters) {
    fields.insert("retrans", access.max_retransmissions.to_string());
    fields.insert("slots", access.spread_slots.to_string());
    fields.insert("barred", flag(access.cell_barred));
    fields.insert("re", flag(!access.reestablishment_allowed));
    // Wireshark shows the emergency call bit in the place of class 10.
    let emergency = u16::from(!access.emergency_calls_allowed) << 10;
    fields.insert("acc", (access.barred_classes | emergency).to_string());
}

/// What Cellscope finds in a block, in the terms of
/// `scripts/check-si-with-tshark.py`.
fn describe(block: &[u8]) -> Fields {
    let mut fields = Fields::new();
    let f = &mut fields;
    let length = BbisFrame::parse(block).unwrap().pseudo_length;
    f.insert("length", length.to_string());
    let name = match parse(block).unwrap() {
        SystemInformation::Type1(si) => {
            put_list(f, &si.cell_channels);
            put_access(f, &si.access);
            "1".into()
        }
        SystemInformation::Type2(si) => {
            put_neighbours(f, &si.neighbours);
            f.insert("ncc", si.ncc_permitted.0.to_string());
            put_access(f, &si.access);
            "2".into()
        }
        SystemInformation::Type2bis(si) => {
            put_neighbours(f, &si.neighbours);
            put_access(f, &si.access);
            "2bis".into()
        }
        SystemInformation::Type2ter(si) => {
            put_list(f, &si.frequencies);
            f.insert("ba", si.ba_ind.to_string());
            f.insert("multiband", si.multiband_reporting.to_string());
            "2ter".into()
        }
        SystemInformation::Type3(si) => {
            f.insert("ci", si.cell_identity.to_string());
            put_area(f, &si.location_area);
            let channel = &si.control_channel;
            f.insert("mscr", flag(channel.msc_release_99));
            f.insert("att", flag(channel.attach_detach));
            f.insert("ag_blocks", channel.access_grant_blocks.to_string());
            let ccch = match channel.ccch {
                CcchConfiguration::Combined => "combined".into(),
                CcchConfiguration::Separate(channels) => channels.to_string(),
                CcchConfiguration::Reserved(_) => "reserved".into(),
            };
            f.insert("ccch", ccch);
            f.insert("cbq3", channel.cell_bar_qualify_3.to_string());
            let period = channel.paging_period_multiframes % 8;
            f.insert("pa_mfrms_mod_8", period.to_string());
            let t3212 = channel.periodic_update_decihours.unwrap_or(0);
            f.insert("t3212", t3212.to_string());
            f.insert("pwrc", flag(si.options.power_control));
            let dtx = match si.options.uplink_dtx {
                UplinkDtx::Allowed => "may",
                UplinkDtx::Required => "shall",
                UplinkDtx::Forbidden => "shall not",
                UplinkDtx::Reserved => "reserved",
            };
            f.insert("dtx", dtx.replace(' ', "_"));
            f.insert("rlt", si.options.radio_link_timeout.to_string());
            put_selection(f, &si.selection);
            put_access(f, &si.access);
            "3".into()
        }
        SystemInformation::Type4(si) => {
            put_area(f, &si.location_area);
            put_selection(f, &si.selection);
            put_access(f, &si.access);
            "4".into()
        }
        SystemInformation::Other(other) => {
            let name = other.to_string();
            let number = name.strip_prefix("System Information ");
            let number = number.or(name.strip_prefix("message type "));
            number.unwrap().to_owned()
        }
        other => panic!("no description for {other:?}"),
    };
    fields.insert("type", name);
    fields
}

fn octets(hex: &str) -> Vec<u8> {
    let octet = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
    (0..hex.len()).step_by(2).map(octet).collect()
}

fn fixtures(directory: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(directory)
}

/// Compares every field that Wireshark shows. Failures name the line and the
/// field but not the values, which can identify a cell. Returns the number of
/// messages of each type, and of values that are not compared: lists that
/// Wireshark shows only in part, and message types unknown to it.
fn check(path: &Path) -> BTreeMap<String, usize> {
    let list = std::fs::read_to_string(path).unwrap();
    let mut types = BTreeMap::new();
    for (i, line) in list.lines().enumerate() {
        let mut words = line.split(' ');
        let found = describe(&octets(words.next().unwrap()));
        let expected: BTreeMap<_, _> = words.map(|w| w.split_once('=').unwrap()).collect();
        for (&name, &value) in &expected {
            if value == "truncated" || value == "unknown" {
                *types.entry(value.to_owned()).or_default() += 1;
                continue;
            }
            let same = found.get(name).is_some_and(|f| f == value);
            assert!(same, "line {}: {name} differs", i + 1);
        }
        for name in found.keys().filter(|&&name| name != "format") {
            let shown = expected.contains_key(name);
            assert!(shown, "line {}: Wireshark has no {name}", i + 1);
        }
        if expected["type"] != "unknown" {
            *types.entry(expected["type"].to_owned()).or_default() += 1;
        }
    }
    types
}

/// Vector set GSM-SI-WS-1 (docs/testing/validation.md): invented messages,
/// decoded by Wireshark, and all message types.
#[test]
fn invented_messages_are_decoded_as_by_wireshark() {
    let types = check(&fixtures("golden/system-information-wireshark.txt"));
    for parsed in ["1", "2", "2bis", "2ter", "3", "4"] {
        assert_eq!(types[parsed], 12, "type {parsed}");
    }
    // All values of the octet, with bit 8 clear, are either named or unknown.
    let named = types.len() - usize::from(types.contains_key("unknown"));
    assert_eq!(named + types["unknown"], 128);
}

/// Vector set GSM-SI-REC-1 (docs/testing/validation.md), and more invented
/// messages. The recorded ones identify cells and are not in Git.
///
/// ```sh
/// cargo test -p cellscope-gsm --test system_information -- --ignored --nocapture
/// ```
#[test]
#[ignore = "needs si-expected-*.txt in fixtures/local"]
fn local_messages_are_decoded_as_by_wireshark() {
    for name in ["recorded", "invented"] {
        let types = check(&fixtures(&format!("local/si-expected-{name}.txt")));
        assert!(!types.is_empty());
        eprintln!("{name}: {types:?}");
    }
}

/// Fields that Wireshark 4.0 does not show, by hand from figures 10.5.2.11.1
/// and 10.5.2.3.1 of TS 44.018 V19.0.0 (GSM-SI-HAND-1).
#[test]
fn fields_that_wireshark_omits() {
    let mut block = [0x2b; 23];
    let head = [0x49, 0x06, 0x1b, 0x12, 0x34, 0x00, 0xf1, 0x10, 0x00, 0x01];
    block[..10].copy_from_slice(&head);
    // Octet 3 of the Control Channel Description: SI22IND, CBQ3, spare,
    // BS-PA-MFRMS. Then T3212, and Cell Options: DN-IND, PWRC, DTX, timeout.
    for (third, options, type_22, period, dynamic) in [
        (0b1000_0111, 0b0111_1111, true, 9, false),
        (0b0110_0110, 0b1000_0000, false, 8, true),
        (0b0000_0000, 0b0000_0000, false, 2, false),
    ] {
        block[10..14].copy_from_slice(&[0, third, 0, options]);
        let SystemInformation::Type3(si) = parse(&block).unwrap() else {
            panic!("not type 3");
        };
        assert_eq!(si.control_channel.type_22_broadcast, type_22);
        assert_eq!(si.control_channel.paging_period_multiframes, period);
        assert_eq!(si.control_channel.periodic_update_decihours, None);
        assert_eq!(si.options.dynamic_arfcn_mapping, dynamic);
    }
}

fn golden_blocks() -> Vec<Vec<u8>> {
    let path = fixtures("golden/system-information-wireshark.txt");
    let list = std::fs::read_to_string(path).unwrap();
    list.lines().map(|line| octets(&line[..46])).collect()
}

/// Octets up to the rest octets, without the pseudo length (tables 9.1.31.1 to
/// 9.1.36.1).
fn mandatory(message_type: u8) -> usize {
    match message_type {
        0x19 | 0x02 => 21,
        0x1a => 22,
        0x03 | 0x1b => 18,
        0x1c => 12,
        _ => 2,
    }
}

#[test]
fn truncated_messages_are_errors() {
    for block in golden_blocks() {
        let message = &block[1..];
        let needed = mandatory(message[1]);
        let whole = SystemInformation::parse(message);
        assert!(whole.is_ok());
        for len in 0..=message.len() {
            let result = SystemInformation::parse(&message[..len]);
            if len < needed {
                assert_eq!(result, Err(SystemInformationError::Truncated));
            } else {
                assert_eq!(result, whole);
            }
        }
    }
}

/// `SplitMix64`.
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Results of a parsed message that must hold for any input.
fn check_ranges(message: &SystemInformation) {
    let list = match message {
        SystemInformation::Type1(si) => &si.cell_channels,
        SystemInformation::Type2(si) => &si.neighbours.frequencies,
        SystemInformation::Type2bis(si) => &si.neighbours.frequencies,
        SystemInformation::Type2ter(si) => &si.frequencies,
        SystemInformation::Type3(si) => {
            assert!(si.location_area.mcc.get() < 1000 && si.location_area.mnc.get() < 1000);
            return;
        }
        _ => return,
    };
    assert!(list.arfcns().is_sorted_by(|a, b| a < b));
    assert!(list.arfcns().len() <= 124);
}

/// Any octets give a result or an error, never a panic: every value of every
/// octet of correct messages, and random messages of every length. Tests are
/// built with overflow checks.
#[test]
fn malformed_messages_do_not_panic() {
    let mut accepted = 0_u32;
    let mut parse = |message: &[u8]| {
        if let Ok(message) = SystemInformation::parse(message) {
            check_ranges(&message);
            accepted += 1;
        }
    };
    for block in golden_blocks() {
        for i in 1..block.len() {
            let mut changed = block.clone();
            for value in 0..=u8::MAX {
                changed[i] = value;
                parse(&changed[1..]);
            }
        }
    }
    let mut state = 5;
    for i in 0..300_000 {
        let mut message: Vec<u8> = (0..4)
            .flat_map(|_| random(&mut state).to_le_bytes())
            .collect();
        // Most get a type that is parsed.
        if i % 8 != 0 {
            message[0] = 0x06;
            message[1] = [0x19, 0x1a, 0x02, 0x03, 0x1b, 0x1c][i % 6];
        }
        // Many frequency lists with an end, which random ones rarely have.
        if i % 3 == 0 {
            let end = 3 + i % 17;
            message[end..19].fill(0);
        }
        message.truncate(if i % 5 == 0 { i / 5 % 33 } else { 22 });
        parse(&message);
    }
    assert!(accepted > 100_000, "{accepted}");
}

#[test]
fn other_messages_are_recognised_by_type() {
    // Paging Request Type 1 and Immediate Assignment (table 10.4.1): no part of
    // the content appears in the result.
    for message_type in [0b0010_0001, 0b0011_1111] {
        let result = SystemInformation::parse(&[0x06, message_type, 1, 2, 3, 4]);
        let other = MessageType::Other(message_type);
        assert_eq!(result, Ok(SystemInformation::Other(other)));
    }
    let type_13 = SystemInformation::parse(&[0x06, 0x00, 1, 2, 3]);
    let expected = SystemInformation::Other(MessageType::SystemInformation13);
    assert_eq!(type_13, Ok(expected));
}

#[test]
fn messages_of_other_protocols_are_errors() {
    use SystemInformationError::{ProtocolDiscriminator, SkipIndicator};
    let parse = |first| SystemInformation::parse(&[first, 0x00]);
    assert!(parse(0x06).is_ok());
    assert_eq!(parse(0x05), Err(ProtocolDiscriminator(5)));
    assert_eq!(parse(0x16), Err(SkipIndicator(1)));
}
