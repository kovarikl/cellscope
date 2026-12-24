# Data flow

Status: implemented (M1 to M7).

## End-to-end pipeline

```mermaid
flowchart LR
    SRC["IqSource<br/>(RTL-SDR · SigMF file · synthetic)"]
    CONV["Format conversion<br/>cu8 → Complex&lt;f32&gt;"]
    PSD["Spectrum analysis<br/>(dsp: windowed FFT / PSD)"]
    CAND["Carrier candidates<br/>(power vs. noise floor, on ARFCN raster)"]
    TUNE["Channel selection<br/>(mix to baseband, filter, resample)"]
    FCCH["FCCH detection<br/>coarse frequency offset"]
    SCH["SCH sync<br/>timing, BSIC, frame number"]
    BCCH["BCCH bursts → de-interleave → decode → Fire check"]
    L2["LAPDm Bbis<br/>L3 message bytes"]
    RR["System Information parsing<br/>MCC MNC LAC CI · neighbours · params"]
    AGG["Observation aggregation<br/>(scanner)"]
    EVT["Events / state / results<br/>to frontends"]

    SRC --> CONV --> PSD --> CAND --> TUNE --> FCCH --> SCH --> BCCH --> L2 --> RR --> AGG --> EVT
    PSD -. "spectrum snapshots (decimated)" .-> EVT
```

| Stage | Crate | Milestone | Inputs → outputs |
|---|---|---|---|
| Band planning | scanner (uses `gsm::band`, `sdr::TuningCapabilities`) | M2 | band set × device capabilities → list of tunable centre frequencies and ARFCNs; untunable bands reported, not silently dropped. |
| Acquisition | sdr / backend | M1 | device or file → buffers of raw samples with sample-clock index. |
| Conversion | sdr | M1 | `cu8` bytes → `Complex<f32>` (convention in `cellscope_sdr::sample`). |
| Spectrum analysis | dsp | M2 | samples → averaged PSD bins with frequency axis. |
| Candidate detection | scanner (+ dsp helpers) | M2 | PSD → ARFCNs with relative power above a measured noise floor. |
| Channel selection | dsp + gsm::phy | M3 | wideband samples → single-carrier baseband at a GSM-friendly rate. |
| FCCH / SCH | gsm::phy, gsm::coding | M3 | baseband → frequency offset estimate, burst timing, BSIC, TDMA frame number. |
| BCCH decode | gsm::bcch (gsm::phy, gsm::coding) | M4 | baseband + SCH results of one cell → 23-octet blocks from frames 2 to 5 of 51, with Fire-code pass/fail. Other frames are not demodulated. |
| L2/L3 | gsm::l2, gsm::rr | M5 | blocks → typed System Information messages. |
| Aggregation | scanner | M6 | receptions of a channel → one observation per cell (messages, identity, neighbours, level, quality, first and last seen). |

## Scan strategy with a single narrowband receiver

An RTL-SDR covers a few MHz at a time; the E-GSM 900 downlink is 35 MHz wide
(925–960 MHz, TS 45.005 §2). A scan is therefore a sequence of **hops**:

1. **Survey:** step the centre frequency across the band. At each step,
   collect enough samples for an averaged PSD, then record power per ARFCN
   inside the usable (filter-flat) part of the captured bandwidth.
2. **Rank:** pick candidate ARFCNs by relative power above the local noise
   floor (`cellscope_scanner::detect`). Leakage from adjacent channels and
   aliases of strong carriers are discounted. Each candidate has a shape:
   carrier, tone or broadband. The BCCH carrier transmits in every timeslot,
   with dummy bursts filling idle ones (TS 45.002 §6.5.1, TS 45.008 §7.1).
   This could tell BCCH carriers from others; it is not used yet.
3. **Dwell:** tune to each hop that has candidates (or, on request, to all), and
   decode all its selected channels from one capture. By default it lasts 2 s,
   long enough to see FCCH, SCH and a complete set of System Information messages. By
   the schedule in TS 45.002 §6.3.1.3, types 1, 2, 3, 4 and either 2bis or 2ter
   are sent within 8 multiframes, 1.9 s. If a cell sends both 2bis and 2ter,
   type 2ter may take 4 such cycles, 7.5 s.

Single-pass mode runs survey + dwell once. Continuous mode repeats and
updates observations; a channel decoded less than `revisit` ago is only surveyed.

### Which receptions become a cell

A cell needs two synchronisation bursts that agree, or one and a block that passes
the Fire code. Bursts alone pass their parity check by chance about once in 2000.
Receptions belong to the same cell if band, channel and BSIC are equal and no
location area or cell identity contradicts it; if one does, they are two cells.

Selecting by power misses weak cells: in three sets of recordings, 0 to 2 of 16 or
17 cells ([benchmarks](../testing/benchmarks.md)). `ChannelSelection::All` finds
them and takes about six times the computing.

### Measured survey figures (M2, RTL-SDR Blog V4, macOS)

| Quantity | Value |
|---|---|
| Usable part of 2.4 MS/s | ±1.0 MHz, ten channels per hop |
| E-GSM 900 | 18 hops, 6.7 s at 100 ms per hop |
| Overhead per hop | 0.27 s (stream restart) |
| Computing | far faster than real time, see [benchmarks](../testing/benchmarks.md) |

### Sample rates

- GSM symbol rate is 1 625/6 ksymb/s ≈ 270.833 ksymb/s (TS 45.004 §2.1).
- The V4 delivered 2.4 MS/s for 60 s without loss and loses samples at
  3.2 MS/s (measured in M1 on macOS, `docs/development/hardware.md`).
- Captures are at any convenient rate. `gsm::phy::ChannelSelector` resamples
  each carrier to four samples per symbol, 1.0833 MS/s
  ([ADR 0010](../adr/0010-resampling.md)). Buffer positions map back to the
  capture without a delay.

## Data products

| Product | Rate | Delivered how |
|---|---|---|
| Raw IQ | MS/s | Never leaves the scan. Recording to SigMF is a separate function (`cellscope_sdr::sigmf::record`, `cellscope record`). |
| Spectrum snapshots | one per surveyed hop | Latest-value slot; frontends may miss snapshots (by design). |
| Cell discovered | per cell | Event, never lost. |
| Cell updated, candidates, progress, warnings | per hop or pass | Event; the latest replaces a waiting one. |
| Final results | once | `ScanResult` value, also after cancelling or a failure. |
