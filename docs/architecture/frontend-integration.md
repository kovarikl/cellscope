# Frontend integration

Status: **proposed interface** (ADR 0005), implemented in M6. The sketch below
shows the intended contract, not final signatures.

## Goal

The same scanner library serves the CLI today and a TUI, a Tauri app, a
native GUI, a local web dashboard or a remote monitoring service later,
without the library knowing about any of them.

## Contract

```rust,ignore
// cellscope-scanner (M6) — sketch, not final
pub fn enumerate_devices(backends: &[&dyn DeviceBackend]) -> Vec<DeviceInfo>;

pub struct ScanConfig {
    pub bands: Vec<Band>,          // from cellscope-gsm
    pub mode: ScanMode,            // SinglePass | Continuous { revisit }
    pub dwell: DwellPolicy,
    pub gain: GainSetting,         // Auto | Manual(tenths of dB) within capabilities
    pub frequency_correction_ppm: Option<f64>,
}

impl ScanConfig {
    /// Checks the config against a source's declared capabilities and
    /// returns the plan: tunable bands/ARFCNs and the ones that are not.
    pub fn plan(&self, caps: &SourceCapabilities) -> Result<ScanPlan, ConfigError>;
}

pub fn start(plan: ScanPlan, source: Box<dyn IqSource>) -> Result<(ScanHandle, Events), StartError>;

impl ScanHandle {
    pub fn cancel(&self);                       // idempotent
    pub fn pause(&self) -> Result<(), Unsupported>;  // file sources only, at first
    pub fn resume(&self) -> Result<(), Unsupported>;
    pub fn state(&self) -> ScanSnapshot;        // versioned, consistent
    pub fn latest_spectrum(&self) -> Option<SpectrumSnapshot>;
    pub fn join(self) -> ScanResult;            // blocks until finished
}

pub enum ScanEvent {
    Started { plan_summary },
    Progress { phase, fraction, center },         // coalesced
    CarrierCandidate { arfcn, band, relative_power },
    CellDiscovered { key, observation },
    CellUpdated { key, observation },             // may be coalesced
    Warning { kind, message },                    // recoverable
    Finished { reason: Completed | Cancelled | Failed(error) },
}
```

`Events` is a receiver with `recv`, `recv_timeout` and `try_iter`, so a UI
loop can poll it and a thread can block on it.

## Who does what

| Concern | Library (scanner and below) | Frontend |
|---|---|---|
| Device enumeration | Backends report `DeviceInfo` + capabilities | Choose a backend and device; construct it |
| Validation | `ScanConfig::plan` checks against capabilities | Show errors and untunable bands to the user |
| Running | Threads, cancellation, backpressure | Keep a handle; send commands |
| State | Consistent snapshots and ordered events | Render; reconcile by sequence number |
| Spectrum | Decimated latest-value snapshots | Draw at its own frame rate |
| Results | `ScanResult` (plain data) | Export JSON/CSV, display, store |
| Logging | Emit `tracing` events | Install a subscriber |

## Serialization boundary

- Domain and result types derive `serde::{Serialize, Deserialize}` behind an
  optional `serde` feature (core, gsm vocabulary types, scanner results).
  Default builds of library crates stay dependency-free.
- Exported JSON has a top-level `"schema_version"`. CSV exports are flat
  per-cell rows documented in `docs/` when M7 defines them.
- Tauri/web frontends serialize events with the same types; no
  frontend-specific DTOs inside the libraries.

## Example: a future Tauri app

A Tauri command starts a scan on a dedicated thread, forwards `ScanEvent`s to
the webview as Tauri events, and polls `latest_spectrum()` on a timer for the
plot. Cancel maps to `ScanHandle::cancel`. No Tauri types cross into
`cellscope-*` crates; the Tauri crate lives outside this workspace or in a
separate, non-default member.

## Not decided yet

- Whether pause is offered for live devices (pausing a live stream equals
  discarding samples; may be modelled as "stop acquisition, keep state").
- Multi-device scans (one plan across several receivers).
- Remote monitoring transport (out of scope until a frontend needs it).
