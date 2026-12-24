# 0011 — Scan pipeline and event delivery

- Status: Accepted
- Date: 2026-12-23

## Context

ADR 0007 fixed the threads and queues before there was anything to run on them.
Two questions were left for M6: whether a scan can be paused on a live receiver,
and whether many carriers of one capture need a channeliser. Two more came up:
what a hop looks like in memory, and how to keep a slow frontend from losing
cells without blocking the decoder.

Measured on four captures of 2 s, 2.4 MS/s, ten channels each (Apple M1 Pro,
[benchmarks](../testing/benchmarks.md)): selecting a channel takes 0.16 s per
second of signal, synchronising 0.016 s, BCCH blocks 0.0002 s.

## Decision

1. **One selector per carrier, one processing thread.** Computing for a
   whole scan with 29 candidates took 9.9 s; receiving 18 hops of 2 s takes at
   least 36 s. Processing is not the limit for a scan of candidates.
2. **A capture is a whole hop.** All channels of a hop are decoded from the same
   2 s of signal, so its samples have to be kept anyway. Two captures exist per
   scan. A job for the acquisition thread carries one; it returns with the result.
   While one hop is received, the previous one is processed.
3. **The scanner waits between hops, never inside one.** The stream is stopped
   there. Slow processing makes a scan longer and costs no samples. Dropping on
   overrun (ADR 0007) stays inside the backend, for the time of a hop.
4. **Pause works with every source.** It takes effect between captures, where the
   stream is stopped anyway. At most two hops under way are finished first.
5. **Events wait in a queue of their own** (a mutex and a condition variable). A
   new event replaces a waiting one that it makes obsolete: progress, an update of
   the same cell, the same candidate, the same warning (counts are added). A
   `CellDiscovered` and the start and end of the scan are never replaced. So the
   queue is bounded by the number of channels, hops and cells, and the scan never
   waits for the frontend.
6. **One queue per thread to wait for.** The control thread receives results,
   panics and the wake-up for a command from one `sync_channel`.

## Consequences

- Memory for samples is fixed and known from the plan
  (`ScanPlan::capture_bytes`): 77 MB at 2.4 MS/s and 2 s.
- Every hop restarts the stream, 0.27 s on the RTL-SDR (measured in M2).
- Decoding *all* 174 channels takes longer than receiving them. More processing
  threads, or a channeliser, would help there and are left for M8.
- Sequence numbers of events have gaps where one was replaced.
- `crossbeam-channel` is not needed.

## Alternatives considered

- **Streaming blocks through the queue** (the sketch in `concurrency.md`): needs
  less memory if one channel is decoded, but every channel needs the same samples,
  and a slow processor would have to drop some of them.
- **`sync_channel` for events:** a sender cannot replace waiting items, so a full
  channel means blocking the scan or losing events.
- **Polyphase channeliser:** computes all channels at once, but gains nothing
  while reception is the limit, and would be a second path to validate.
- **Pausing inside a hop:** loses samples, and the messages of the hop with them.
