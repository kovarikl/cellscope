# Frontend integration

Status: **implemented** in `cellscope-scanner` (ADR 0005 and 0012, M6 and M7), except
for the serialization of events.

## Goal

The same scanner library serves the CLI today and a TUI, a Tauri app, a
native GUI, a local web dashboard or a remote monitoring service later,
without the library knowing about any of them.

## Contract

```rust,ignore
let mut config = ScanConfig::new(vec![Band::EGsm900]);  // one pass, candidates, 2 s
config.mode = ScanMode::Continuous { revisit };
config.survey.gain = gain;                              // and sample rate, correction

// Checks everything against the source; knows the hops, the memory needed and
// the channels that cannot be received.
let plan = config.plan(source.capabilities())?;
let (handle, events) = scan::start(plan, source)?;      // Box<dyn IqSource>

handle.cancel();                                        // also pause(), resume()
handle.state();                                         // consistent snapshot
handle.latest_spectrum();
let result = handle.join();                             // waits; ScanResult
```

The signatures are in the API documentation (`cargo doc -p cellscope-scanner`), the
delivery rules in [concurrency.md](concurrency.md), a complete consumer in
`crates/cellscope-cli/src/scan.rs`.

`Events` has `recv`, `recv_timeout` and `try_iter` and is an iterator, so a UI loop
can poll it and a thread can block on it. A frontend that does not want events drops
it.

## Who does what

| Concern | Library (scanner and below) | Frontend |
|---|---|---|
| Device enumeration | Backends (not the scanner) list their devices and capabilities | Choose a backend and device; construct it |
| Validation | `ScanConfig::plan` checks against capabilities | Show errors and untunable bands to the user |
| Running | Threads, cancellation, backpressure | Keep a handle; send commands |
| State | Consistent snapshots and ordered events | Render; reconcile by sequence number |
| Spectrum | Latest-value snapshots, one per surveyed hop | Draw at its own frame rate |
| Results | `ScanResult` (plain data) | Export JSON/CSV, display, store |
| Logging | Report through events and results; no `tracing` in the scanner so far | Install a subscriber |

## Serialization boundary

- `cellscope_scanner::export::Report` is the document for a `ScanResult`, with a
  `schema_version` ([ADR 0012](../adr/0012-export-format.md)). It implements
  `serde::Serialize` behind the optional feature `serde`, which also adds it to the
  message and vocabulary types of `cellscope-gsm`. The CLI writes it as JSON, and its
  cells as CSV: [output formats](../output-formats.md).
- Events are not serializable yet. When a frontend needs it, it belongs into the same
  module; no frontend-specific types inside the libraries.

## Example: a future Tauri app

A Tauri command starts a scan on a dedicated thread, forwards `ScanEvent`s to
the webview as Tauri events, and polls `latest_spectrum()` on a timer for the
plot. Cancel maps to `ScanHandle::cancel`. No Tauri types cross into
`cellscope-*` crates; the Tauri crate lives outside this workspace or in a
separate, non-default member.

## Not decided yet

- Multi-device scans (one plan across several receivers).
- Remote monitoring transport (out of scope until a frontend needs it).
