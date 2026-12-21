# 0002 — SDR hardware abstraction

- Status: Accepted (principles). The trait shape below is Proposed and is
  finalised in M1.
- Date: 2026-12-21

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
   of assuming. `TuningCapabilities` and `SampleFormat` exist today (M0).
3. **Pull-based, caller-owned buffers** (proposed):

   ```rust,ignore
   pub trait IqSource: Send {
       fn capabilities(&self) -> &SourceCapabilities;
       fn configure(&mut self, cfg: &StreamConfig) -> Result<AppliedConfig, SourceError>;
       fn start(&mut self) -> Result<(), SourceError>;
       /// Fills `buf`; returns sample count and stream metadata (first-sample
       /// index, discontinuity flag). Must return within `timeout`.
       fn read(&mut self, buf: &mut [Complex<f32>], timeout: Duration)
           -> Result<ReadInfo, SourceError>;
       fn stop(&mut self) -> Result<(), SourceError>;
   }
   ```

   `configure` returns what the device actually applied (e.g. a rounded
   sample rate or gain), because real devices do not apply requests exactly.
4. **Errors** distinguish: invalid configuration (vs capabilities), transient
   (timeout, overrun → retry/warn), device lost (fatal for the scan),
   end of stream (files).
5. **Cleanup** by `Drop`; `stop` is idempotent. Cancellation is the caller's
   loop observing a token between bounded-time `read`s.

## Consequences

- File and synthetic sources share the same path as live hardware, so most
  scanner tests run with no device.
- A callback-based driver (librtlsdr's async API) has to be adapted onto a
  pull interface inside the backend.

## Alternatives considered

- **Callback/push API:** matches librtlsdr async reads, but pushes threading
  decisions onto every consumer and makes file sources awkward.
- **Iterator of owned buffers:** allocation per buffer unless pooled; a pool
  can still be layered on top of `read`.
- **SoapySDR as the abstraction:** wide hardware support, but adds a native
  C++ dependency for every user. Possible future *backend*, not the model.
