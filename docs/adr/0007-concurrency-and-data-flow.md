# 0007 — Concurrency and data flow

- Status: Accepted (principles); channel crate choice in M1.
- Date: 2026-12-21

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

Full rationale: `docs/architecture/concurrency.md`.

## Alternatives considered

- **Tokio everywhere:** forces a runtime on all consumers; the work is
  CPU/device-bound, so async brings little.
- **Rayon data parallelism:** may help later for multi-carrier decode within
  one capture; not needed for the baseline pipeline.
