# 0007 — Concurrency and data flow

- Status: Accepted. Channel choice decided in M1. The event channel and the flow
  of IQ inside the scanner are settled in [ADR 0011](0011-scan-pipeline.md).
- Date: 2026-12-21, channel choice 2026-12-22

## Decision

- Dedicated std threads: acquisition (owns the device), processing, scanner
  control. No async runtime in libraries.
- Two data planes: (1) high-rate IQ through a fixed pool of recycled buffers
  and a bounded queue; (2) low-rate application events through a separate
  bounded channel with coalescing, plus a latest-value slot for spectrum.
- Live sources drop and count samples on overrun; file sources block.
- Every buffer carries its first sample index; discontinuities are explicit.
- Cancellation via a shared token and bounded-time reads; workers joined on
  drop; worker panics surface as a `Failed` event.

- Channels: `std::sync::mpsc::sync_channel`; no channel crate. Every queue
  so far has one producer, one consumer and one thing to wait for. The
  RTL-SDR backend uses a pair (full and free buffers) as its recycled pool.
  `crossbeam-channel` remains the fallback if a thread has to wait on several
  channels at once (M6).
- On overrun the *incoming* transfer is dropped, not the oldest queued one: a
  std sender cannot remove queued items, and either way the reader sees one
  gap of known size.

Full rationale: `docs/architecture/concurrency.md`.

## Alternatives considered

- **Tokio everywhere:** forces a runtime on all consumers; the work is
  CPU/device-bound, so async brings little.
- **Rayon data parallelism:** may help later for multi-carrier decode within
  one capture; not needed for the baseline pipeline.
