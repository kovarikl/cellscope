# Standards register

Baseline: **3GPP Release 19**, as published by ETSI in October 2025 (V19.0.0)
for the GSM/EDGE radio specifications, plus TS 24.008 V19.5.0 for the common
information elements that TS 44.018 delegates to it.

Status: verified on 2026-12-21. Versions and titles below were read from the
3GPP archive listings, the 3GPP portal/series index and the ETSI deliver
server. The title pages of the downloaded PDFs confirm each version.

## Why this baseline

- GSM broadcast channels (FCCH, SCH, BCCH) and the System Information
  messages used for cell identity have been stable for many releases. The
  newest complete release gives the most corrected text, and later releases
  only add features (EC-GSM-IoT, VAMOS, etc.) that Cellscope ignores.
- Rel-19 is the newest release for which all ten GSM documents have a
  published version (19.0.0, uploaded 2025-10-14). The 3GPP `latest/` tree
  also lists Rel-20 and Rel-21 directories, but no 45/44-series Rel-20
  versions appeared in the archive listings on 2026-12-21.
- 3GPP and ETSI texts are technically identical. We cite the **3GPP number
  and clause**, and download the **ETSI PDF**, which can be read directly
  (3GPP archives ship zipped Word files).

Changing the baseline is an ADR-level decision (see ADR 0003).

## Register

Local copies: run `scripts/fetch-standards.sh`. Files go to
`docs/standards/local/` (git-ignored) and are checked against
[`checksums.sha256`](checksums.sha256). **Do not commit the PDFs.** 3GPP/ETSI
copyright terms allow downloading but do not grant a right to redistribute.

| 3GPP spec | Version | Official title (3GPP) | ETSI publication / PDF | Relevant clauses | Implementation relevance |
|---|---|---|---|---|---|
| TS 45.001 | 19.0.0 | GSM/EDGE Physical layer on the radio path; General description | [ETSI TS 145 001 V19.0.0](https://www.etsi.org/deliver/etsi_ts/145000_145099/145001/19.00.00_60/ts_145001v190000p.pdf) | 2 Set of channels; 4 Block structures; 5 Multiple access and timeslot structure; 7 Coding and interleaving | Orientation: how the physical-layer specs fit together. No requirements implemented directly. |
| TS 45.002 | 19.0.0 | GSM/EDGE Multiplexing and multiple access on the radio path | [ETSI TS 145 002 V19.0.0](https://www.etsi.org/deliver/etsi_ts/145000_145099/145002/19.00.00_60/ts_145002v190000p.pdf) | 3.3.2 Broadcast channels (FCCH, SCH, BCCH); 4.3.3 TDMA frame number; 5.2.3 Normal burst; 5.2.4 Frequency correction burst; 5.2.5 Synchronization burst; 5.2.6 Dummy burst; 6.3.1.3 Mapping of BCCH data; 7 mapping tables (51-multiframe) | M3: burst layouts, training sequences, 51-multiframe position of FCCH/SCH/BCCH, frame-number arithmetic. |
| TS 45.003 | 19.0.0 | GSM/EDGE Channel coding | [ETSI TS 145 003 V19.0.0](https://www.etsi.org/deliver/etsi_ts/145000_145099/145003/19.00.00_60/ts_145003v190000p.pdf) | 4.1 SACCH coding (reused by BCCH); 4.4 BCCH/PCH/AGCH/… coding; 4.7 SCH coding | M3 (SCH: 25 info + 10 parity + 4 tail → 78 bits); M4 (BCCH: 184 info + 40 Fire parity + 4 tail → 456 bits, interleaving over 4 bursts). |
| TS 45.004 | 19.0.0 | GSM/EDGE Modulation | [ETSI TS 145 004 V19.0.0](https://www.etsi.org/deliver/etsi_ts/145000_145099/145004/19.00.00_60/ts_145004v190000p.pdf) | 2 GMSK: 2.1 symbol rate, 2.3 differential encoding, 2.4 filtering, 2.5 output phase | M3: GMSK reference model for demodulator and synthetic generator. Symbol rate 1 625/6 ksymb/s (§2.1). |
| TS 45.005 | 19.0.0 | GSM/EDGE Radio transmission and reception | [ETSI TS 145 005 V19.0.0](https://www.etsi.org/deliver/etsi_ts/145000_145099/145005/19.00.00_60/ts_145005v190000p.pdf) | 2 Frequency bands and channel arrangement (band list, Tables 2-1/2-2); 6 Receiver characteristics | **Implemented (M0):** band edges and fixed ARFCN designation in `cellscope-gsm::band`. M2+: receiver reference performance for test design. |
| TS 45.008 | 19.0.0 | GSM/EDGE Radio subsystem link control | [ETSI TS 145 008 V19.0.0](https://www.etsi.org/deliver/etsi_ts/145000_145099/145008/19.00.00_60/ts_145008v190000p.pdf) | 6 Idle mode tasks (6.2 cell selection measurements, 6.6.1 monitoring of level and BSIC); 8.1 RXLEV (8.1.4 range); 8.2.4 RXQUAL range | M2/M6: what "signal strength" means in GSM terms. Cellscope reports *relative* levels (uncalibrated receiver); RXLEV mapping only after calibration. |
| TS 45.010 | 19.0.0 | GSM/EDGE Radio subsystem synchronization | [ETSI TS 145 010 V19.0.0](https://www.etsi.org/deliver/etsi_ts/145000_145099/145010/19.00.00_60/ts_145010v190000p.pdf) | 3.1 Timing state; 4 Timing of transmitted signals; 5.1 Frequency source (BTS accuracy) | M3: timing model, BTS frequency accuracy bounds for offset search ranges. |
| TS 44.004 | 19.0.0 | GSM/EDGE Layer 1; General Requirements *(from the ETSI cover page)* | [ETSI TS 144 004 V19.0.0](https://www.etsi.org/deliver/etsi_ts/144000_144099/144004/19.00.00_60/ts_144004v190000p.pdf) | 7.10 Order of bit transmission | M3 (SCH) and M4 (BCCH): which bit of an octet is d(0). Added 2026-12-23. |
| TS 44.006 | 19.0.0 | Mobile Station - Base Station System (MS - BSS) interface; Data Link (DL) layer specification | [ETSI TS 144 006 V19.0.0](https://www.etsi.org/deliver/etsi_ts/144000_144099/144006/19.00.00_60/ts_144006v190000p.pdf) | 5.1, 5.2 Frame format Bbis; 8.8.3 N201 | M5: framing of BCCH blocks. Format Bbis has no length indicator; the first octet is the L2 pseudo length of TS 44.018 10.5.2.19. |
| TS 44.018 | 19.0.0 | Mobile radio interface layer 3 specification; GSM/EDGE Radio Resource Control (RRC) protocol | [ETSI TS 144 018 V19.0.0](https://www.etsi.org/deliver/etsi_ts/144000_144099/144018/19.00.00_60/ts_144018v190000p.pdf) | 9.1.31–9.1.36 System Information types 1, 2, 2bis, 2ter, 3, 4; 9.1.30a Synchronization channel information (BSIC, reduced frame number); 9.1.43a SI 13 (presence only); 10.5.2.1b Cell Channel Description; 10.5.2.3 Cell Options (BCCH); 10.5.2.4 Cell Selection Parameters; 10.5.2.11 Control Channel Description; 10.5.2.22 Neighbour Cell Description; 10.5.2.13 Frequency List; 10.5.2.29 RACH Control Parameters | M3 (SCH payload bit order), M5 (SI parsing, neighbour lists, frequency list decoding). |
| TS 24.008 | 19.5.0 | Mobile radio interface Layer 3 specification; Core network protocols; Stage 3 *(from the ETSI V19.5.0 cover page)* | [ETSI TS 124 008 V19.5.0](https://www.etsi.org/deliver/etsi_ts/124000_124099/124008/19.05.00_60/ts_124008v190500p.pdf) | 10.5.1.1 Cell identity; 10.5.1.3 Location Area Identification (MCC, MNC, LAC encoding) | M5: TS 44.018 §10.5.1 says these IEs are "specified in … 3GPP TS 24.008". Needed for MCC/MNC/LAC/CI. |

Title sources: 45.001–45.008 from their 3GPP portal pages (specification IDs
2705–2710); 45.002 also from portal ID 2706; 45.010, 44.006 and 44.018 from
the 3GPP 45-series and 44-series index pages.

### Candidate additions (not in baseline yet)

| Spec | Why it may be needed | Status |
|---|---|---|
| TS 23.003 Numbering, addressing and identification | Definition of MCC/MNC/LAI/CGI as identifiers (24.008 gives the encoding). | Not reviewed. M5 did not need it. |
| TS 24.007 Mobile radio interface signalling layer 3; general aspects | Protocol discriminator values: TS 44.018 §10.2 refers to it. M5 uses 0110 for RR, marked UNVERIFIED. | Not downloaded. Owner decision, see project-state. |
| TS 45.008 Annex / TS 45.005 §6 reference sensitivity | Choosing SNR levels for robustness tests (M8). | Already in baseline docs; specific clauses not yet reviewed. |

## Non-standards references

| Reference | Version / date | Source | Use | License note |
|---|---|---|---|---|
| RTL-SDR Blog V4 Users Guide | Retrieved 2026-12-21 | https://www.rtl-sdr.com/V4/ | Driver requirements, HF upconversion, bias tee, V4 detection by EEPROM strings. | Documentation only. |
| Osmocom rtl-sdr (librtlsdr) | 2.0.3 (tag 2026-08-11); V4 support since 2.0.0 per `debian/changelog` | https://github.com/osmocom/rtl-sdr | Candidate native driver; behaviour reference for tuner switching. | GPL-2.0 (C library; only linked, never copied, if chosen). |
| rtl-sdr-blog driver fork | V1.4.1 | https://github.com/rtlsdrblog/rtl-sdr-blog | Original V4 driver. | GPL-2.0. |
| SigMF specification | v1.2.6 (per sigmf.org on 2026-12-21) | https://sigmf.org/ | Recording metadata format candidate (`cu8`, `.sigmf-meta`/`.sigmf-data`). | Spec text CC-BY-SA-4.0; implementing the format is unrestricted. |
| gr-gsm | GNU Radio 3.10 port | https://github.com/ptrkrysik/gr-gsm | External validation tool only (M3–M5). | GPL-3.0: do not copy code. |

## Known extraction caveat

Text extracted from these PDFs (via `scripts/extract-standards-text.py`)
garbles equations: e.g. the GMSK filter definition in TS 45.004 §2.4 comes out
unreadable. Always confirm a formula or constant against the rendered PDF
page before using it.
