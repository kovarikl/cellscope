# Architecture overview

Cellscope is layered so that radio processing, GSM protocol handling and scan
orchestration are libraries, and every user interface is a thin consumer.

```mermaid
flowchart TB
    subgraph Frontends["Frontends (consumers)"]
        CLI["cellscope-cli<br/>(M0 skeleton, M7)"]
        FUT["future: TUI · Tauri · native GUI · web dashboard"]
    end
    subgraph App["Application layer"]
        SCN["cellscope-scanner (M2/M6)<br/>scan lifecycle · events · state · results"]
    end
    subgraph Domain["Signal and protocol layer"]
        GSM["cellscope-gsm<br/>bands · PHY · coding · L2 · RR"]
        DSP["cellscope-dsp (M2)<br/>PSD · filters · resampling · mixing"]
    end
    subgraph IO["IQ input layer"]
        SDR["cellscope-sdr<br/>IqSource · capabilities · formats"]
        RTL["cellscope-rtlsdr<br/>backend, not a default member"]
        FILE["recorded + synthetic sources (in cellscope-sdr)"]
    end
    CORE["cellscope-core<br/>Frequency · ranges · (measurements, timestamps, observations)"]

    CLI --> SCN
    FUT -.-> SCN
    SCN --> GSM
    SCN --> DSP
    SCN --> SDR
    GSM --> DSP
    RTL --> SDR
    FILE --- SDR
    CLI -. composition root: constructs backend .-> RTL
    SCN --> CORE
    GSM --> CORE
    DSP --> CORE
    SDR --> CORE
```

## Crates

| Crate | Status | Responsibility | Must not |
|---|---|---|---|
| `cellscope-core` | exists | Small value types shared by ≥ 2 crates: `Frequency`, `FrequencyRange`; later measurement units, sample-clock timestamps, cell observation record. | Hold GSM-, device- or UI-specific logic; become a utility drawer; have third-party deps (serde behind a feature is the planned exception). |
| `cellscope-sdr` | exists | The IQ input model: sample formats, tuning/gain/sample-rate capabilities, the `IqSource` trait, recorded (SigMF) and synthetic sources, SigMF writer, conformance suite. | Contain FFI or a device driver; know about GSM. |
| `cellscope-rtlsdr` | exists | RTL-SDR backend implementing `IqSource`, device enumeration, capability reporting for V4 (R828D), cancellation-safe reads. Isolates the driver choice (ADR 0009). | Be a default workspace member; leak its types past its API. |
| `cellscope-dsp` | exists | Generic DSP on `Complex<f32>` buffers: windowed FFT/PSD, frequency shifting, FIR filtering, decimation/resampling, power measurement. No protocol knowledge. | Depend on `cellscope-gsm` or `cellscope-sdr`. |
| `cellscope-gsm` | exists | All GSM-specific processing: band/ARFCN tables, burst models, GMSK demodulation, FCCH/SCH sync, SCH decoding (done); BCCH decoding, LAPDm, System Information parsing (M4, M5). | Depend on SDR crates; decode non-broadcast content. |
| `cellscope-scanner` | exists: planning, survey, detection; rest M6 | Scan planning from band × device capabilities, device coordination, worker threads, observation aggregation, command/state/event model, structured results. | Depend on a specific backend or UI framework. |
| `cellscope-cli` | exists | Argument parsing, logging setup, output formatting (table/JSON/CSV), process lifecycle, choosing and constructing the backend. | Contain DSP, protocol or scan logic. |

### Why these crate boundaries (and not more)

Crate boundaries are used where they enforce something: the compiler and
`cargo deny` then prevent `gsm → sdr` or `dsp → gsm` edges, keep the native
driver out of default builds, and let frontends depend on the scanner alone.

- `dsp` is separate from `gsm` because spectrum analysis (M2) needs it with
  no GSM knowledge, and keeping protocol constants out of DSP primitives is
  the point of the boundary.
- Recorded and synthetic sources stay **inside** `cellscope-sdr`: they have no
  native deps, and a separate crate per source would add packaging with no
  benefit.
- GSM layers (`phy`, `coding`, `l2`, `rr`) are **modules** of one crate:
  they are used together and need no separate dependency rules.
- Crates are created in the milestone that gives them real content. Empty
  placeholder crates are deliberately not created.

## Key properties

- **Hardware-independent core.** Plain `cargo build` and `cargo test` build no
  driver. With `--workspace` (as in CI) the RTL-SDR backend is compiled too,
  but it is pure Rust: no command needs a native library or a device.
  Everything up to and including BCCH decoding is testable from files.
- **Frontend independence.** The scanner exposes commands, a state snapshot
  and an event stream as plain Rust types with optional serde. See
  [frontend-integration.md](frontend-integration.md).
- **Separate data planes.** High-rate IQ flows through recycled buffers between
  dedicated threads. Low-rate application events flow through a separate
  bounded channel. See [concurrency.md](concurrency.md) and
  [data-flow.md](data-flow.md).
- **Standards traceability.** Every spec-derived element maps to a clause.
  See [../standards/traceability.md](../standards/traceability.md).

## Decisions

See [../adr/README.md](../adr/README.md). Relevant: ADR 0001 (workspace),
0002 (SDR abstraction), 0004 (native boundaries), 0005 (frontend interface),
0007 (concurrency).
