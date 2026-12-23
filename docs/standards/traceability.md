# Standards traceability matrix

Maps each standards-derived requirement to its implementation and the tests
that check it. One row per requirement. Add the row in the same change as the
code.

Status values: `planned` · `implemented` (code + tests pass) · `validated`
(also checked against an independent source listed in
[`../testing/validation.md`](../testing/validation.md)) · `hardware-verified`
(also observed on live signals).

| ID | Requirement | Source | Implementation | Tests | Status |
|---|---|---|---|---|---|
| GSM-FREQ-001 | Channel spacing is 200 kHz. | TS 45.005 V19.0.0 §2 | `cellscope_gsm::band::CHANNEL_SPACING_HZ` | `band::tests::downlink_reverse_mapping`, `every_carrier_lies_inside_its_band` | implemented |
| GSM-FREQ-002 | Fixed ARFCN → `Fl(n)`/`Fu(n)` mapping for GSM 450, 480, 850, P/E/R/ER-GSM 900, DCS 1800, PCS 1900. | TS 45.005 V19.0.0 §2 Table 2-2 | `cellscope_gsm::band::Band::{uplink, downlink}` | `band::tests::golden_uplink_downlink_pairs` (vector set GSM-FREQ-GOLDEN-1), `arfcn_range_boundaries`, `channel_counts` | validated (hand-computed vectors) |
| GSM-FREQ-003 | Downlink (base transmit) band edges per band. | TS 45.005 V19.0.0 §2 items iii, iv, viii–xi, xiii–xv | `Band::downlink_band` | `band::tests::every_carrier_lies_inside_its_band` (cross-checks against GSM-FREQ-002) | implemented |
| GSM-FREQ-004 | P ⊂ E ⊂ R ⊂ ER-GSM 900 nesting. | TS 45.005 V19.0.0 §2 items x, xi, xv | `Band` segment tables | `band::tests::nested_gsm900_bands_agree` | implemented |
| GSM-FREQ-005 | ARFCNs 512–810 are band-dependent (DCS vs PCS, `BAND_INDICATOR`). | TS 45.005 V19.0.0 §2 | `Arfcn` carries no band; every lookup takes a `Band` | `band::tests::golden_uplink_downlink_pairs` (512 in both bands) | implemented |
| GSM-FREQ-006 | Dynamically mapped ARFCNs (Table 2-1). | TS 45.005 V19.0.0 §2 Table 2-1, TS 44.018 SI 14/15 | — | — | out of scope (not planned) |
| GSM-PHY-001 | GMSK symbol rate 1/T = 1 625/6 ksymb/s. | TS 45.004 V19.0.0 §2.1 | `cellscope_gsm::phy::SYMBOL_RATE_HZ` | `cellscope-gsm` `tests/synchronisation.rs`; `cellscope-scanner` `tests/recordings.rs` (GSM-SCH-REC-1): burst times over 2 s within 7.4 µs | validated (numpy, real signals) |
| GSM-PHY-002 | GMSK Gaussian filter, BT = 0.3; differential encoding; output phase. | TS 45.004 V19.0.0 §2.2–2.6 (PDF pages 7–8) | `phy::sch`: receiver uses the sign per bit that follows from §2.3 and measures the pulse; the pulse itself is only in the test generator | `tests/synchronisation.rs` (`tests/support`), `tests/recordings.rs` | receiver validated on real signals; generator internally consistent |
| GSM-PHY-003 | Timeslot of 156.25 symbol periods, 1250 per TDMA frame. | TS 45.002 V19.0.0 §5.2.2 (PDF page 22) | `phy::burst::FRAME_SYMBOLS`, `sync::FRAME_SAMPLES` | `tests/synchronisation.rs::a_sequence_continues_across_the_end_of_the_hyperframe`, `tests/recordings.rs` | validated (GSM-SCH-REC-1) |
| GSM-PHY-004 | Frequency correction burst: 148 zero bits, a tone 1625/24 kHz above the carrier. | TS 45.002 V19.0.0 §5.2.4 (PDF pages 32–33) | `phy::fcch` | `phy::fcch::tests`, `tests/synchronisation.rs` | validated on real signals |
| GSM-PHY-005 | Synchronization burst structure and extended training sequence. | TS 45.002 V19.0.0 §5.2.5 Tables 5.2.5-1 to -3 (PDF page 33) | `phy::burst`, `phy::sch` | `phy::burst::tests`, `tests/synchronisation.rs::the_training_sequence_fits_completely`, `tests/recordings.rs` | validated (GSM-SCH-REC-1) |
| GSM-PHY-006 | FCCH/SCH/BCCH positions in the 51-multiframe on TS0. | TS 45.002 V19.0.0 §6.3, clause 7 Table 3 (PDF page 85) | `phy::sch::receive`: SCH one frame after FCCH; `cellscope_gsm::bcch`: BCCH Norm in frames 2 to 5. BCCH Ext (6 to 9) shares its frames with paging and is not received | `tests/synchronisation.rs`, `tests/broadcast.rs`, `tests/recordings.rs` | validated (GSM-SCH-REC-1, GSM-BCCH-REC-1) |
| GSM-PHY-007 | TDMA frame number range 0..FN_MAX = 2 715 647; T1, T2, T3. | TS 45.002 V19.0.0 §3.3.2.2.1 (PDF page 13), §4.3.3 (page 21) | `cellscope_gsm::FrameNumber` | `frame::tests` | implemented |
| GSM-PHY-008 | Spectrum of a GMSK carrier: power in 120 kHz, adjacent channel leakage, density at the channel boundary. Derived, not stated in the specification. | TS 45.004 V19.0.0 §2.1, §2.4–2.6 | `cellscope_gsm::modulation` | `cellscope-scanner` `tests/survey.rs::gmsk_carriers_are_found_with_their_power` (GSM-GMSK-1) | validated (numpy) |
| GSM-PHY-009 | The BCCH carrier (C0) transmits in every timeslot of every frame, with dummy bursts where nothing else is sent. | TS 45.002 V19.0.0 §6.5.1 i) (PDF page 69); TS 45.008 V19.0.0 §7.1 (page 48) | — | — | confirmed in the text, not used yet. The level may vary: other modulations up to 6 dB lower, and up to 6 dB outside BCCH/CCCH timeslots in power reduction operation (TS 45.008 §7.1) |
| GSM-PHY-010 | Normal burst for GMSK: fields, tail bits, eight training sequences; on the BCCH the training sequence code is the BCC. | TS 45.002 V19.0.0 §5.2.3.1 Tables 5.2.3-1, -2, 5.2.3a (PDF page 23) | `phy::burst`, `phy::normal` | `phy::burst::tests`, `tests/broadcast.rs::every_training_sequence_fits_completely`, `tests/recordings.rs` | validated (GSM-BCCH-REC-1) for the six codes in the recordings; the other two rest on the transcription |
| GSM-COD-001 | SCH coding: 25 information bits, 10 parity bits (generator D¹⁰+D⁸+D⁶+D⁵+D⁴+D²+1, remainder all ones), 4 tail bits, rate ½ convolutional code → 78 bits. | TS 45.003 V19.0.0 §4.7 (PDF page 154) | `cellscope_gsm::coding::sch` | `coding::sch::tests` (GSM-SCH-AIR-1, GSM-SCH-HAND-1) | validated (blocks of real base stations; by hand) |
| GSM-COD-002 | BCCH coding: 184 information bits, Fire code g(D) = (D²³+1)(D¹⁷+D³+1) adding 40 parity bits (remainder all ones), 4 tail bits → 228 bits, rate ½ code → 456 bits. Bit m of octet n is d(8(n-1)+m-1). | TS 45.003 V19.0.0 §4.1.1–4.1.3, §4.4 (PDF pages 148–149, 151); TS 44.004 V19.0.0 §7.10 | `cellscope_gsm::coding::bcch`, `coding::convolutional` (shared with the SCH) | `coding::bcch::tests` (GSM-BCCH-OSMO-1, GSM-FIRE-HAND-1), `tests/recordings.rs` (GSM-BCCH-REC-1) | validated (Osmocom's encoder and decoder, real signals) |
| GSM-COD-003 | Interleaving of 456 coded bits over 4 normal bursts, and their places in the burst. | TS 45.003 V19.0.0 §4.1.4, §4.1.5 (PDF page 149), Table 1 (page 315) | `coding::bcch::interleaved_position`, `phy::burst::normal_coded_bit` | `coding::bcch::tests` (GSM-INTERLEAVE-1, GSM-BCCH-OSMO-1), `phy::burst::tests` | validated (Osmocom's encoder, printed table) |
| GSM-L2-001 | BCCH block as LAPDm frame of format Bbis: 23 octets (N201), all information field, no header or length indicator. The first octet is the L2 pseudo length: value in bits 8 to 3, bits 2 and 1 "01"; receivers should ignore the value. | TS 44.006 V19.0.0 §5.1 figure 1 (PDF page 11), §5.2 (page 12), §8.8.3 (page 52); TS 44.018 V19.0.0 §10.5.2.19 (page 412) | `cellscope_gsm::l2` | `l2::tests` | implemented |
| GSM-RR-001 | SCH information: BSIC (NCC, BCC) and reduced TDMA frame number bit layout; frame number from T1, T2, T3'. | TS 44.018 V19.0.0 §9.1.30a (PDF page 244); TS 44.004 V19.0.0 §7.10 (page 52); TS 45.010 V19.0.0 §4 i) (page 11) | `cellscope_gsm::rr::sch` | `rr::sch::tests` (GSM-SCH-HAND-2), `coding::sch::tests` (GSM-SCH-AIR-1), `tests/recordings.rs` | validated on real signals, see note 1 |
| GSM-RR-002 | System Information 3: Cell Identity, LAI, Control Channel Description, Cell Options (BCCH), Cell Selection Parameters, RACH Control Parameters. Rest octets are not parsed. | TS 44.018 V19.0.0 §9.1.35 (PDF pages 248–252), §10.5.2.3 (page 361), §10.5.2.4 (page 363), §10.5.2.11 (page 377), §10.5.2.29 (page 462) | `rr::system_information` | `tests/system_information.rs` (GSM-SI-WS-1, GSM-SI-REC-1, GSM-SI-HAND-1) | validated against Wireshark, see note 2 |
| GSM-RR-003 | System Information 4: LAI, Cell Selection Parameters, RACH Control Parameters. The CBCH description and rest octets are not parsed. | TS 44.018 V19.0.0 §9.1.36 (PDF pages 248–252), §10.5.2.4 (page 363), §10.5.2.29 (page 462) | `rr::system_information` | `tests/system_information.rs` (GSM-SI-WS-1, GSM-SI-REC-1) | validated against Wireshark, see note 2 |
| GSM-RR-004 | System Information 1: Cell Channel Description, RACH Control Parameters. | TS 44.018 V19.0.0 §9.1.31 (PDF page 248), §10.5.2.1b (page 352), §10.5.2.29 (page 462) | `rr::system_information` | `tests/system_information.rs` (GSM-SI-WS-1, GSM-SI-REC-1) | validated against Wireshark, see note 2 |
| GSM-RR-005 | System Information 2/2bis/2ter: neighbour cell descriptions with EXT-IND, BA-IND and multiband reporting; NCC Permitted. The lists are not merged (M6). | TS 44.018 V19.0.0 §9.1.32–9.1.34 (PDF pages 248–252), §10.5.2.22, §10.5.2.22a (page 423), §10.5.2.27 (page 459) | `rr::system_information` | `tests/system_information.rs` (GSM-SI-WS-1, GSM-SI-REC-1), `rr::system_information::tests` | validated against Wireshark, see note 2; no type 2bis was received |
| GSM-RR-006 | Frequency list decoding (bit map 0, range 1024/512/256/128, variable bit map). | TS 44.018 V19.0.0 §10.5.2.1b (PDF page 352), §10.5.2.13 (page 383), Annex J.6 (page 586) | `rr::frequency_list` | `rr::frequency_list::tests` (GSM-RANGE-J6), `tests/system_information.rs` (GSM-SI-WS-1, GSM-SI-REC-1) | validated against Wireshark and the worked example; received lists use only bit map 0 and the variable bit map |
| GSM-RR-007 | Message types of the RR protocol; messages other than the six above are recognised and skipped. Skip indicator 0000. | TS 44.018 V19.0.0 §10.2, §10.3.1 (PDF page 345), §10.4 Table 10.4.1 (page 346) | `rr::message_type`, `rr::system_information` | `rr::message_type::tests`, `tests/system_information.rs` (GSM-SI-WS-1) | validated against Wireshark except six types it does not name. The protocol discriminator value 0110 is **UNVERIFIED**: it is defined in TS 24.007, not in the baseline; Wireshark and all received messages agree with it |
| GSM-CN-001 | Location Area Identification encoding (MCC, MNC incl. 3-digit, LAC). | TS 24.008 V19.5.0 §10.5.1.3 (PDF page 495) | `rr::identity` | `rr::identity::tests` (GSM-LAI-HAND-1), `tests/system_information.rs` (GSM-SI-WS-1, GSM-SI-REC-1) | validated against Wireshark, 2- and 3-digit MNC |
| GSM-CN-002 | Cell identity: two octets, most significant first. | TS 24.008 V19.5.0 §10.5.1.1 (PDF page 494) | `rr::system_information` | `tests/system_information.rs` (GSM-SI-WS-1, GSM-SI-REC-1) | validated against Wireshark |
| GSM-MEAS-001 | Relative signal level reporting; RXLEV mapping only with calibration. | TS 45.008 V19.0.0 §8.1 | relative levels: `cellscope_scanner::survey`, `detect` (dBFS, dB above floor); no RXLEV | `tests/survey.rs` | relative levels implemented; RXLEV not planned without calibration |

Note 1 (GSM-RR-001): TS 44.018 §9.1.30a gives the fields and refers to TS 44.004
for the order in which bits are sent. §7.10 there: bit m of octet n is
d(8(n-1) + m-1), so bit 1 of each octet comes first. It gives the same formula
for whole octets (BCCH) and for other block sizes (the 25 bits of the SCH). For
the latter it names TS 45.003 clause 5, although the SCH is in clause 4.7. Real
cells confirm the order: frame numbers count correctly over an hour, the BCC
equals the training sequence code of the BCCH, as TS 45.002 §5.2.3 requires, and
Osmocom's decoder gives the same BSICs.

Note 2 (System Information): compared with TShark 4.0.17 on 72 invented messages
in Git, 6000 more kept locally, and all 50 different messages received
([validation.md](../testing/validation.md)). Fields that Wireshark does not show
(SI22IND, DN-IND, the highest bit of BS-PA-MFRMS) rest on hand-made vectors.
Reserved values of CCCH-CONF and DTX are passed on, where a mobile station would
ignore the message (§8.1, §8.5).
