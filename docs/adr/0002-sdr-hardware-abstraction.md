# 0002 — SDR hardware abstraction

- Status: Accepted. Interface finalised in M1.
- Date: 2026-12-21, finalised 2026-12-22

## Context

Sources include RTL-SDR devices, SigMF recordings, synthetic generators and
possibly other SDRs later. Devices differ in tuning range, sample rates,
gains and formats. Most of the pipeline must be developed and tested without
hardware.

## Decision

1. `cellscope-sdr` defines the hardware-independent model. Backends implement
   it in their own crates. No backend type appears in another crate's API.
2. **Capabilities are explicit data**: tunable ranges (possibly with gaps),
   supported sample rates (discrete set or ranges), gain model (discrete
   steps / continuous / AGC only), native sample format, frequency correction
   support. The scanner plans from these and reports untunable bands instead
   of assuming. `SourceCapabilities::check` validates a request the same way
   for every source.
3. **Pull-based, caller-owned buffers:**

   ```rust,ignore
   pub trait IqSource: Send {
       fn capabilities(&self) -> &SourceCapabilities;
       fn configure(&mut self, cfg: &StreamConfig) -> Result<AppliedConfig, SourceError>;
       fn start(&mut self) -> Result<(), SourceError>;
       /// Fills `buf`; returns sample count and stream metadata (first-sample
       /// index, discontinuity). Must return within `timeout`.
       fn read(&mut self, buf: &mut [Sample], timeout: Duration)
           -> Result<ReadInfo, SourceError>;
       fn stop(&mut self) -> Result<(), SourceError>;
   }
   ```

   `configure` returns what the device actually applied (e.g. a rounded
   sample rate or gain), because real devices do not apply requests exactly.
4. **Errors** (`SourceError`) distinguish: invalid configuration (vs
   capabilities), wrong call order, timeout (transient), end of stream
   (files), source unavailable (absent, busy, no permission), device lost
   (fatal), file I/O, other driver errors.
5. **Lost samples are data, not errors.** A read never spans a break. The
   first read after one carries a `Discontinuity` with the number of lost
   samples, or `None` if the source cannot tell. Known losses advance the
   sample index, so it stays a clock.
6. **Cleanup** by `Drop`; `stop` is idempotent. Cancellation is the caller's
   loop observing a token between bounded-time `read`s. The bound is the
   timeout plus `READ_OVERHEAD` (100 ms, a scheduling allowance).
7. **Retuning** is stop → configure → start, and every start is a new stream
   with sample index 0. There is no call that retunes a running stream.
8. **Samples are always `Complex<f32>`.** `cu8` maps to
   `(b - 127.5) / 127.5`: symmetric, full scale ±1.0, and exactly
   invertible, so recording in the native format needs no second raw-byte
   read path. The alternative offset 128 (SigMF Python) differs by a constant
   of 1/255 of full scale, about -48 dBFS at DC.
9. **The contract is executable:** `cellscope_sdr::testing::conformance`
   checks it, and every source runs the suite, the RTL-SDR included.

## Consequences

- File and synthetic sources share the same path as live hardware, so most
  scanner tests run with no device.
- A callback-based driver (`rtl-sdr-rs`, librtlsdr) has to be adapted onto a
  pull interface inside the backend.
- A retune costs a full stream restart: median about 0.22 s on the V4 (see
  `docs/development/hardware.md`). A retune call on the running
  stream is the obvious extension. M2 decided against it: an E-GSM 900 survey
  takes 6.7 s, 4.9 s of it retuning. That is small next to the dwell on each
  candidate, which needs seconds to receive the System Information (M5).
  Reconsider if continuous mode (M6) spends most of its time surveying.
- Device enumeration is a function of the backend crate, not part of this
  model, until a second backend shows what is common.

## Alternatives considered

- **Callback/push API:** matches librtlsdr async reads, but pushes threading
  decisions onto every consumer and makes file sources awkward.
- **Iterator of owned buffers:** allocation per buffer unless pooled; a pool
  can still be layered on top of `read`.
- **SoapySDR as the abstraction:** wide hardware support, but adds a native
  C++ dependency for every user. Possible future *backend*, not the model.
