# Data flow

Status: implemented up to candidate detection (M1, M2); the rest is **design**.
Numbers marked UNVERIFIED must be measured before relying on them.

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
| BCCH decode | gsm::phy, gsm::coding | M4 | bursts at known frame positions → 184-bit blocks with Fire-code pass/fail. |
| L2/L3 | gsm::l2, gsm::rr | M5 | blocks → typed System Information messages. |
| Aggregation | scanner | M6 | per-carrier decode results → cell observations (identity, neighbours, level, quality, timestamps, decode statistics). |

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
3. **Dwell:** for each candidate, tune so the carrier is inside the passband
   (offset from DC to avoid the DC spike), and capture long enough to see
   FCCH, SCH and a complete set of System Information messages. The time
   needed depends on the SI scheduling in TS 44.018 / TS 45.002 §6.3.1.3 and
   is to be determined in M5.

Single-pass mode runs survey + dwell once. Continuous mode repeats and
updates observations; the scheduler may revisit known cells less often than
it surveys.

### Measured survey figures (M2, RTL-SDR Blog V4, macOS)

| Quantity | Value |
|---|---|
| Usable part of 2.4 MS/s | ±1.0 MHz, ten channels per hop |
| E-GSM 900 | 18 hops, 6.7 s at 100 ms per hop |
| Overhead per hop | 0.27 s (stream restart) |
| Computing | far faster than real time, see [benchmarks](../testing/benchmarks.md) |

### Sample rates (open)

- GSM symbol rate is 1 625/6 ksymb/s ≈ 270.833 ksymb/s (TS 45.004 §2.1).
- The V4 delivered 2.4 MS/s for 60 s without loss and loses samples at
  3.2 MS/s (measured in M1 on macOS, `docs/development/hardware.md`).
- Choice between (a) capturing at an integer multiple of the symbol rate,
  using the RTL2832U's internal resampler, and (b) capturing at a convenient
  rate and resampling rationally in `dsp` is an open question for M3. (b) is
  the default assumption because it works for recordings at any rate.

## Data products

| Product | Rate | Delivered how |
|---|---|---|
| Raw IQ | MS/s | Never leaves the processing pipeline, except optionally to a recorder sink (M1/M7) writing SigMF. |
| Spectrum snapshots | ≤ a few Hz, decimated bins | Latest-value slot; frontends may miss snapshots (by design). |
| Carrier candidates, cell discovered/updated | per event | Lossless application event channel. |
| Progress | coalesced | Event channel, coalesced so it cannot flood. |
| Final results | once per pass | `ScanResult` value, exportable to JSON/CSV by frontends. |
