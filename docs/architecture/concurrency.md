# Concurrency model

Status: **implemented** (ADR 0007, [ADR 0011](../adr/0011-scan-pipeline.md)):
`cellscope_scanner::scan`. The RTL-SDR backend has one more thread of its own,
with a buffer pool, behind `IqSource`.

## Threads

```mermaid
flowchart LR
    subgraph Ctl["Control thread"]
        C["plan passes · select channels · aggregate · emit events"]
    end
    subgraph Device["Acquisition thread"]
        RD["tune · start · read a hop · stop"]
    end
    subgraph Proc["Processing thread"]
        P["PSD · channel selection · sync · decode"]
    end
    subgraph FE["Frontend (any runtime)"]
        F["UI loop / CLI / async task"]
    end

    C -- "jobs, each with memory for a hop" --> RD
    RD -- captures --> P
    P -- "results, memory comes back" --> C
    C -- "events (coalescing queue)" --> F
    C -- "state, spectrum (latest value)" --> F
    F -- "cancel, pause, resume" --> C
```

| Thread | Owns | Blocks on |
|---|---|---|
| Acquisition | the device (`IqSource` is `Send`, not shared) | the next job; the device, 100 ms at most per read; the source while it tunes, starts and stops |
| Processing | DSP and GSM state | the next capture |
| Control | the plan, the captures not under way | one queue: results, panics and wake-ups for commands |
| Frontend | its own UI state | whatever its runtime wants; never on the IQ path |

There is one processing thread. Decoding several carriers of a capture in parallel
is a possible M8 optimisation; it would help a scan of all channels, not one of
the candidates ([benchmarks](../testing/benchmarks.md)).

## Rules

1. **No async runtime in library crates.** `core`, `sdr`, `dsp`, `gsm` and
   `scanner` use `std` threads and synchronous channels. Async frontends wrap
   the scanner handle (e.g. `spawn_blocking`, or a thread that forwards events
   into their channel). Reason: the work is CPU- and device-bound, and tying
   libraries to one runtime would force that choice on every frontend.
2. **The IQ path is never bounded by a consumer.** Raw samples are never sent
   through the application event channel. A slow UI cannot stall acquisition.
3. **Bounded everything.** Two captures exist per scan, one being received and one
   being processed; their size follows from the plan. If processing falls behind,
   the next hop starts later. The stream is stopped between hops, so nothing is
   lost. Within a hop, a live backend that is not read in time **drops the
   incoming transfer and counts the gap**; a file source waits.
4. **Discontinuities are explicit.** A capture remembers where samples were lost.
   The parts before and after are decoded separately, so sync and decode never
   splice unrelated samples.
5. **Event delivery semantics.**
   - The start and end of a scan and every `CellDiscovered` are delivered, in
     order. The scan never waits for the frontend.
   - Whatever repeats replaces its predecessor if that is still waiting: progress,
     `PassFinished`, `Paused`/`Resumed`, `CellUpdated` of the same cell, a
     candidate on the same channel, a warning of the same kind at the same
     frequency (its counts are added up). An update has everything known about the
     cell, so nothing is lost. This also bounds the queue.
   - Spectra use a latest-value slot with a sequence number. Missing one is
     allowed.
6. **Snapshot consistency.** `ScanHandle::state()` returns a copy taken under one
   lock, so a frontend never sees a half-updated cell list. It has the number of
   the last event it includes.
7. **Cancellation.** Every loop checks a shared flag. The bound is one read
   timeout (100 ms), plus the time the source needs to tune, start, stop and close, plus
   one step of computing. With an RTL-SDR: up to 0.4 s, most of it for tuning
   ([benchmarks](../testing/benchmarks.md)). Cancelling twice does nothing. The scan ends with
   `Finished(Cancelled)` and partial results.
8. **Pause** takes effect between captures, after at most two hops under way.
9. **Cleanup.** Dropping the handle cancels the scan and waits for its threads. The
   source is dropped on the acquisition thread before `Finished`. A panic in any
   thread ends the scan with `Failed`, not a hang.
10. **Errors.** Lost samples, a stalled hop and a stream that is too short become
    warnings and statistics. The scan fails if the source fails, if three hops in
    a row stall, or if a survey could not measure any hop. Partial results are
    kept.

## Channel implementation

`std::sync::mpsc::sync_channel` between the threads of the scan; a mutex and a
condition variable for the events, because waiting ones have to be replaced
(ADR 0011).

## Tests

`crates/cellscope-scanner/tests/scan.rs`: cancellation with a blocking source, a
consumer that reads nothing, lost samples, stalls, a lost device, panics, pause.
Long runs follow in M8. See [`../testing/strategy.md`](../testing/strategy.md).
