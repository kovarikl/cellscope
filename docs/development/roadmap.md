# Roadmap

Milestones are ordered by dependency, not by date. A milestone is complete
only when every acceptance criterion holds and the definition of done in
`AGENTS.md` is met. Do not weaken criteria to close a milestone; record gaps
in project-state instead.

```mermaid
flowchart LR
    M0[M0 Foundation] --> M1[M1 IQ input]
    M1 --> M2[M2 RF observation]
    M2 --> M3[M3 GSM PHY]
    M3 --> M4[M4 BCCH decoding]
    M4 --> M5[M5 Protocol]
    M2 --> M6[M6 Scanner]
    M5 --> M6
    M6 --> M7[M7 CLI + live]
    M7 --> M8[M8 Robustness + perf]
```

## M0 — Engineering foundation

- **Objective:** repository, standards baseline, architecture, tooling, CI,
  and a small but real code base that exercises them.
- **Dependencies:** none.
- **Deliverables:** workspace (core, sdr, gsm, cli); lint/format/deny config;
  CI workflow; AGENTS.md/CLAUDE.md, scoped GSM instructions, skills; docs in
  `docs/`; ADRs 0001–0009; standards fetch script with checksums; band/ARFCN
  tables with golden tests; handoff for M1.
- **Acceptance criteria:** `scripts/check.sh` passes locally; dependency bans
  shown to reject a forbidden edge; every document has project-specific
  content; standards register entries verified against official sources;
  no fake functionality.
- **Tests:** unit tests for core frequency types, sdr capabilities, gsm band
  tables (golden + cross-check); CLI end-to-end tests.
- **Docs:** everything listed in `docs/`.
- **Risks:** CI never executed until a remote exists.
- **Hardware:** none.

## M1 — IQ input foundation

- **Objective:** get IQ samples from a real RTL-SDR Blog V4, from SigMF files
  and from a synthetic generator through one interface.
- **Dependencies:** M0.
- **Deliverables:** `Complex<f32>` sample type and `cu8` conversion;
  `IqSource` trait, `SourceCapabilities` (tuning, sample rate, gain, format),
  `StreamConfig`/`AppliedConfig`, error taxonomy (ADR 0002); SigMF reader and
  writer for the fields in `docs/testing/fixtures.md`; synthetic source
  (tones, noise, seeded); `cellscope-rtlsdr` crate (non-default member)
  after the ADR 0009 spike; device enumeration; recording to SigMF; a
  hardware-enabled CI compile job.
- **Acceptance criteria:**
  - File and synthetic sources pass the same conformance test suite
    (configure/start/read/stop, end of stream, cancellation within a stated
    bound, discontinuity reporting).
  - `cu8` conversion verified against hand-computed values.
  - SigMF files written by Cellscope are read back, and a SigMF file written
    by an independent tool (e.g. SigMF Python or GNU Radio) is read
    correctly.
  - On hardware (owner-run): V4 enumerated with capabilities; recording at
    the chosen rate for ≥ 60 s with zero dropped buffers; a known strong
    carrier appears at the expected frequency (± documented tolerance).
  - ADR 0009 decided; dependency register updated.
- **Tests:** conformance suite; conversion; SigMF round trip + external file;
  mock-device error injection (disconnect, timeout); opt-in hardware tests.
- **Docs:** ADR 0002 finalised, 0006/0009 decided; hardware.md updated with
  measured facts; fixtures.md SigMF extension keys finalised.
- **Risks:** V4 driver behaviour on macOS; USB throughput limits; pure-Rust
  driver maturity.
- **Hardware:** RTL-SDR Blog V4 + 900 MHz antenna (owner).

## M2 — RF observation

- **Objective:** survey a band and find candidate GSM carriers with relative
  power.
- **Dependencies:** M1.
- **Deliverables:** `cellscope-dsp` (windowed FFT PSD, averaging, frequency
  shift, FIR, decimation); scan planning in a first `cellscope-scanner`
  (band × capabilities → hops, untunable report); candidate detection on the
  ARFCN raster with noise-floor estimate; spectrum snapshots; first
  benchmarks.
- **Acceptance criteria:** synthetic multi-tone and GMSK-like inputs at known
  frequencies/powers are detected at the right ARFCN with power error within
  a derived tolerance; hop plan covers E-GSM 900 with no gaps given a
  capability set; DC spike and band edges handled; on a real recording, the
  candidate list matches independently identified carriers (owner-verified).
- **Tests:** PSD bin mapping, Parseval-style power checks, filter responses,
  hop planning, detection vs SNR.
- **Docs:** data-flow.md updated with measured rates; dependencies.md
  (rustfft, num-complex, benchmarking crate).
- **Risks:** RTL-SDR spurs and image responses mistaken for carriers.
- **Hardware:** for the real-recording check.

## M3 — GSM physical layer

- **Objective:** find FCCH, synchronise to SCH, decode BSIC and frame number.
- **Dependencies:** M2.
- **Deliverables:** `gsm::phy` (channel selection to a GSM rate, FCCH
  detector + frequency estimate, SB correlation with the extended training
  sequence, GMSK demodulation), SCH decoding in `gsm::coding` (parity,
  convolutional decoding), SCH information parsing (TS 44.018 §9.1.30a);
  deterministic synthetic FCCH/SCH fixtures with documented generation.
- **Acceptance criteria:** BSIC and FN decoded correctly from synthetic
  bursts across documented frequency offset, timing offset and SNR ranges;
  SCH decoding validated against at least one independent vector
  (GSM-COD-001); on a real recording, BSIC matches an independent tool.
- **Risks:** GMSK modelling errors shared between generator and demodulator —
  mitigated by independent vectors.
- **Hardware:** recording only.

## M4 — Broadcast channel decoding

- **Objective:** decode BCCH blocks with error detection.
- **Dependencies:** M3.
- **Deliverables:** normal-burst demodulation with training-sequence channel
  estimation, de-interleaving, Viterbi decoding, Fire-code check
  (TS 45.003 §4.1); 51-multiframe BCCH scheduling (TS 45.002 §6.3).
- **Acceptance criteria:** 23-octet BCCH payloads from a real recording
  match an independent decoder byte for byte for all blocks that tool
  decodes; Fire code rejects corrupted blocks; decode rate vs SNR measured
  on synthetic data and recorded.
- **Tests:** golden vectors GSM-COD-002/003; corrupted-block tests.
- **Hardware:** recording only.

## M5 — GSM protocol layer

- **Objective:** turn BCCH payloads into cell information.
- **Dependencies:** M4.
- **Deliverables:** `gsm::l2` (Bbis framing, length indicator) and `gsm::rr`
  (SI 1, 2, 2bis, 2ter, 3, 4; recognise others by type), LAI/CI decoding
  (TS 24.008), neighbour lists and frequency list decoding, cell selection
  parameters.
- **Acceptance criteria:** parsers validated against independently decoded
  messages (Wireshark/gr-gsm) including 2- and 3-digit MNC cases; malformed
  input never panics (property tests); every field traceable.
- **Hardware:** recording only.

## M6 — Scanner application layer

- **Objective:** complete scan orchestration as a library.
- **Dependencies:** M2, M5.
- **Deliverables:** `ScanConfig`/`ScanPlan`/`ScanHandle`/`ScanEvent`
  (ADR 0005), threads and queues (ADR 0007), aggregation into observations
  (identity, BSIC, ARFCN, relative level, quality/decode statistics,
  neighbours, first/last seen), single-pass and continuous modes, results.
- **Acceptance criteria:** full scan of a recording produces the expected
  cell set; cancellation latency within the documented bound; bounded memory
  under slow consumers; no lifecycle/cell event loss; worker panic becomes
  `Failed`.
- **Hardware:** none required (replay); optional live smoke test.

## M7 — CLI and live validation

- **Objective:** usable tool and reproducible demonstrations.
- **Dependencies:** M6.
- **Deliverables:** `cellscope devices | scan | replay | record`, table/JSON/
  CSV output with schema version, documented demo using a published
  recording.
- **Acceptance criteria:** live scan on the V4 finds cells that an
  independent method confirms (owner-run, documented); offline replay
  reproduces committed expected output exactly.
- **Hardware:** V4.

## M8 — Robustness and performance

- **Objective:** confidence under impairment and long runs; release readiness.
- **Dependencies:** M7.
- **Deliverables:** impairment test matrix (docs/testing/strategy.md),
  profiling, measured benchmarks, long-run test, error-recovery paths,
  release checklist (license must be decided by then).
- **Acceptance criteria:** documented decode performance vs SNR/offset;
  real-time processing at the chosen sample rate on a stated reference
  machine (measured); 24 h continuous run without growth in memory or
  handles.

## Future (not scheduled)

GUI application (Tauri or native) on the ADR 0005 interface; spectrum
visualisation; additional SDR backends (e.g. SoapySDR, Airspy, HackRF in
receive mode); additional bands where hardware allows; other cellular
standards (would need their own ADRs and scope review); geographic
visualisation of observed cells (scope review needed: cell locations only,
never subscriber locations).
