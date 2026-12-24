# Test strategy

Testing is part of every task, not a milestone. The design goal is that
everything up to cell identity extraction can be developed and tested with
no SDR attached.

## Layers

| Layer | Where | Runs in CI | Purpose |
|---|---|---|---|
| Unit | `#[cfg(test)] mod tests` in each module | yes | Deterministic logic: frequency maths, ARFCN tables, bit manipulation, field parsing, config validation, error paths. |
| Doc tests | public API docs | yes | Examples compile and stay true. |
| Golden-vector | unit/integration tests reading literals or `fixtures/golden/` | yes | Standards-derived functions against **independent** expected values (see [validation.md](validation.md)). |
| Synthetic signal | `crates/*/tests/`, fixtures from `fixtures/synthetic/` generators | yes | Signal-processing chains on generated IQ with known content, noise, offsets. |
| Recorded IQ replay | `crates/cellscope-scanner/tests/` | only for small committed recordings; large ones opt-in | Real-world signals with documented expected observations. |
| CLI end-to-end | `crates/cellscope-cli/tests/` | yes | Binary behaviour, exit codes, output format. Exists since M0. |
| Robustness | dedicated test modules (M8, some earlier) | yes (bounded duration) | Impairments and failure modes, see below. |
| Hardware | backend crate, opt-in | **no** | Real device behaviour; see [../development/hardware.md](../development/hardware.md). |
| Benchmarks | `benches/` with divan | compile-only | Throughput/latency trends; numbers recorded only from real runs. |

## Rules

1. **Independent validation.** A test that only checks `decode(encode(x)) ==
   x`, with both written by the same author, cannot catch a shared
   misunderstanding of the spec. Every standards-derived component needs at
   least one test whose expected values come from elsewhere: hand
   computation from the spec text, an example in the spec, a published
   capture, or an external tool (gr-gsm, Osmocom) run separately.
2. **Provenance.** Every vector set has an ID and an entry in
   [validation.md](validation.md): where the values came from, who/what
   produced them, and how to reproduce them.
3. **Determinism.** Randomness uses a seeded RNG (SplitMix64 in
   `cellscope_sdr::synthetic`); the seed is in the test. Floating-point comparisons use
   documented tolerances, never `==` (clippy `float_cmp` is on).
4. **No hardware in default tests.** `cargo test --workspace` must pass on a
   machine with no SDR and no SDR drivers.
5. **Failing tests are information.** Never `#[ignore]` or delete a failing
   test to get green; fix it or record the failure in project-state.
6. **Check that tests can fail.** For new standards tables, introduce a
   deliberate error once and confirm a test catches it (done for
   `cellscope-gsm::band` in M0: changing the DCS 1800 origin by 200 kHz
   made `golden_uplink_downlink_pairs` and `every_carrier_lies_inside_its_band`
   fail).

7. **One contract for all sources.** Every `IqSource` runs
   `cellscope_sdr::testing::conformance::check`. The suite is itself tested
   against sources with deliberate defects. For failures of a source,
   use the scripted `cellscope_sdr::testing::MockSource`.

## Robustness plan

| Impairment / failure | How it will be tested | Milestone |
|---|---|---|
| Additive noise | Synthetic bursts at a sweep of SNRs; record decode rate vs SNR (SCH done in M3, BCCH in M4, [benchmarks](benchmarks.md)). | M3–M4, M8 |
| Frequency offset | Synthetic carrier offsets up to the RTL-SDR TCXO bound plus BTS tolerance (TS 45.010 §5.1) (done, ±15 kHz; with the matching sample clock error in M4). | M3 |
| Timing offset / fractional delay | Synthetic captures with sub-sample delays (done). | M3 |
| Sample discontinuities | `MockSource` scripts with losses (M1, done); a scan decodes the parts separately and still finds the cells (M6, done). | M1, M6 |
| Truncated input | Files cut mid-buffer, mid-burst; messages cut at every length (M5, done). | M1, M5 |
| Malformed broadcast messages | Every value of every octet of the golden messages and 300 000 random messages from a fixed seed: no panics, typed errors (done). | M5 |
| Device disconnection | `MockSource` disconnects mid-stream (M1, done); the scan fails and keeps its results (M6, done). Hardware test with a person unplugging: open. | M1, M6 |
| Cancellation | Conformance suite asserts the latency bound (M1, done); scan with a source that blocks for its whole timeout (M6, done). | M1, M6 |
| Queue saturation | A consumer that reads nothing until the end: the scan finishes, the queue stays bounded, no cell is lost (done). A slow processor delays the next hop by design ([ADR 0011](../adr/0011-scan-pipeline.md)). | M6 |
| Panicking worker | A source that panics, and a worker in place of the processing thread: `Failed`, partial results (done). | M6 |
| Long-running operation | Replay loop for N iterations (opt-in long test); check memory and handle counts. | M8 |

## Performance testing

Metrics: IQ conversion and PSD throughput (MS/s per core), end-to-end
real-time factor on recordings, decode latency per BCCH block, scanner
command latency (cancel → finished), RSS over long runs.

Tooling: `divan` for micro-benchmarks (`cargo bench -p cellscope-dsp`); recorded-file replay with timing for end-to-end numbers.
**No performance figure is written in any document until measured;** record
machine, toolchain, command and commit with each result in
[benchmarks.md](benchmarks.md).
