# Concurrency model

Status: **accepted** (ADR 0007). Implemented so far: the acquisition side of
the RTL-SDR backend (`cellscope-rtlsdr`, M1), which keeps its own USB thread
and buffer pool behind `IqSource`. The scanner threads arrive in M6.

## Threads

```mermaid
flowchart LR
    subgraph Device["Acquisition thread (one per source)"]
        RD["IqSource::read(&mut buf)<br/>blocking, bounded timeout"]
    end
    subgraph Proc["Processing thread(s)"]
        P["convert · PSD · sync · decode"]
    end
    subgraph Ctl["Scanner control thread"]
        C["plan hops · tune · aggregate · emit events"]
    end
    subgraph FE["Frontend (any runtime)"]
        F["UI loop / CLI / async task"]
    end
    POOL[("buffer pool<br/>fixed N buffers")]

    POOL -- empty buffers --> RD
    RD -- full buffers (bounded queue) --> P
    P -- returned buffers --> POOL
    P -- decode results --> C
    C -- "events (bounded)" --> F
    C -- "spectrum (latest-value slot)" --> F
    F -- "commands (cancel, pause)" --> C
```

| Thread | Owns | Blocks on |
|---|---|---|
| Acquisition | the device handle (`IqSource` is `Send`, not shared) | the device/file read, with a bounded timeout so cancellation is observed promptly |
| Processing | DSP/GSM state for the current hop | the full-buffer queue |
| Scanner control | scan plan, aggregated observations, state snapshot | decode results and the command channel |
| Frontend | its own UI state | whatever its runtime wants; never on the IQ path |

The number of processing threads starts at one per source. Parallel decoding
of several carriers inside one capture is a possible M8 optimisation, only
after profiling shows a need.

## Rules

1. **No async runtime in library crates.** `core`, `sdr`, `dsp`, `gsm` and
   `scanner` use `std` threads and synchronous channels. Async frontends wrap
   the scanner handle (e.g. `spawn_blocking`, or a thread that forwards events
   into their channel). Reason: the work is CPU- and device-bound, and tying
   libraries to one runtime would force that choice on every frontend.
2. **The IQ path is never bounded by a consumer.** Raw samples are never sent
   through the application event channel. A slow UI cannot stall acquisition.
3. **Bounded everything.** The buffer pool has a fixed size; the full-buffer
   queue holds at most N buffers. When processing falls behind on a live
   device, the acquisition thread **drops the incoming transfer and counts the
   gap** (sample-index discontinuity); it does not grow memory. For file
   sources, the reader blocks instead (no data loss, processing sets the pace).
4. **Sample-clock time.** Every buffer carries the index of its first sample
   since stream start. Discontinuities (overruns, retunes) are explicit
   markers, so sync and decode never silently splice unrelated samples.
5. **Event delivery semantics.**
   - Lifecycle events (started, hop changed, finished, failed) and cell
     events (discovered, updated) are **lossless and ordered**. They use a
     bounded channel; if it fills, the control thread **coalesces** pending
     `CellUpdated` events by cell key (latest wins) instead of blocking the
     decoder. Lifecycle events are rare enough not to need coalescing.
   - Progress is coalesced (only the latest matters).
   - Spectrum snapshots use a single latest-value slot. Missing a snapshot is
     allowed; seeing a stale one is not (each carries a sequence number).
6. **Snapshot consistency.** `ScanHandle::state()` returns a cloned,
   versioned snapshot taken under the control thread's lock, so a frontend
   never sees a half-updated cell list. Event sequence numbers let a
   frontend that re-reads the snapshot know which events it already holds.
7. **Cancellation.** A shared cancel flag (an `Arc<AtomicBool>`-style token)
   is checked by every loop. `IqSource::read` must return within a documented
   bound (timeout) so that cancel latency is bounded. Cancel is idempotent and
   leads to a final `Finished { reason: Cancelled }` event with partial
   results.
8. **Cleanup.** Threads are joined when the handle is dropped or the scan
   ends. Devices are closed by `Drop` on the acquisition thread that owns
   them. A panic in a worker becomes a `Failed` event, not a hang.
9. **Errors.** Recoverable problems (one hop timed out, a CRC failure burst,
   a USB overrun) become `Warning` events and statistics. Unrecoverable ones
   (device gone, file unreadable) end the scan with `Failed` and keep the
   partial results.

## Channel implementation

Decided in M1 (ADR 0007): `std::sync::mpsc::sync_channel` for every queue
above. `crossbeam-channel` (MIT/Apache-2.0, 0.5.17) is the fallback if
`select!` over several channels or profiling justifies it.

## Tests this design needs

Cancellation latency with a blocking source; queue saturation (slow consumer,
slow processing); discontinuity marking; device disconnect mid-read (mock
source); worker panic → `Failed`; long-run memory stability. See
[`../testing/strategy.md`](../testing/strategy.md).
