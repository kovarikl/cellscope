# AGENTS.md — cellscope-gsm (scoped)

Applies in addition to the root [`AGENTS.md`](../../AGENTS.md).

## Responsibility

Everything GSM-specific on the receive side: channel/band definitions,
physical layer (burst structure, GMSK demodulation, FCCH/SCH synchronisation),
channel decoding (de-interleaving, convolutional decoding, parity/Fire code),
LAPDm framing of broadcast blocks, and parsing of System Information messages.

## Rules

- **Native Rust only.** No GSM decoder library, no FFI, no code copied from
  gr-gsm/OsmocomBB/libosmocore (GPL). Reading them to understand an approach
  or to validate results is fine; record it in `docs/testing/validation.md`.
- **Broadcast only.** Implement BCCH/SCH/FCCH paths and the System
  Information messages of TS 44.018 §9.1.31–9.1.43 that are needed for cell
  identity, neighbours and selection parameters. Do not implement paging
  content extraction, dedicated channels, traffic channels or ciphering.
  Paging/AGCH blocks share the CCCH; they may be detected and skipped by
  message type but their contents must not be decoded or stored.
- **Cite the clause.** Each module doc names its specs; each constant or
  table cites spec, version (V19.0.0 unless the register says otherwise) and
  clause. Add the requirement to `docs/standards/traceability.md`.
- **No hardware types.** Inputs are sample slices (`&[Complex<f32>]`) or bit/soft-bit buffers with explicit sample rate and timing context.
  Never depend on `cellscope-sdr` or a backend.
- **Layered modules, private internals.** `band`, `phy`, `coding`, `rr`,
  `frame`, `sync`, `bcch` exist; `l2` is planned. Expose results (decoded blocks, parsed messages),
  not intermediate machinery, unless a test or the scanner needs it.
- **Malformed input is normal.** Parsers return typed errors for truncated
  or inconsistent messages; they never panic or index out of bounds.
- **Bit order.** TS 44.018 and TS 45.003 use different bit-numbering
  conventions. Every bit-level function documents which convention its input
  uses, and tests include at least one vector whose bytes were taken from an
  independent source.

## Validation specific to this crate

- Golden vectors computed by hand from the spec or captured from an external
  tool, with provenance in `docs/testing/validation.md`.
- Round-trip (encode → decode) tests are welcome as *additional* checks but
  never the only check for a standards-derived component.
- DSP-heavy code (from M3): follow
  [`docs/development/dsp-guidelines.md`](../../docs/development/dsp-guidelines.md)
  and run the `dsp-review` skill before declaring done.
