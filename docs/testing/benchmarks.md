# Benchmarks

Only measured numbers. Add machine, toolchain, commit and command to each set.

## 2026-12-23, M6: complete scans

Apple M1 Pro, macOS 27.2, Rust 1.100.1, release build. Source: recordings, which
deliver as fast as they are read, so these are computing times. Live scans are at
the end of this section.

Cost of each step, four recordings of 2 s at 2.4 MS/s, ten channels each, seconds
of one core per channel and second of signal (temporary program, not in Git):

| Step | Mean | Largest |
|---|---|---|
| Channel selection | 0.157 | 0.175 |
| Synchronisation | 0.016 | 0.020 |
| BCCH blocks | 0.0002 | 0.0008 |

Whole E-GSM 900 band in 18 recordings of 2 s (`m3-live`), nothing else running,
`/usr/bin/time -l target/release/examples/scan [-a] <recordings>` (since M7:
`target/release/cellscope replay [--all-channels] <recordings>`):

| Channels decoded | Duration | Largest resident memory | Cells |
|---|---|---|---|
| 29 candidates | 9.9 s | 125 MB | 16 |
| all 174 | 59.0 s | 127 MB | 18 |

The two captures take 77 MB of it.

Cancelling a scan of all channels at 30 moments, from the call to the last event:
median 3.3 ms, longest 18.1 ms; with other tests running, 3.7 ms and 29.6 ms.
Reading a file does not block. A source that blocks adds up to 100 ms, and its own
tuning, start, stop and closing:
`cargo test --release -p cellscope-scanner --test scan_recordings cancel -- --ignored --nocapture`.

Cells found among the candidates only, compared with all channels:

| Recordings | Cells in all channels | Channels decoded | Found | Blocks decoded of the missed |
|---|---|---|---|---|
| `m2-egsm`, 1 s | 16 | 38 | 14 | 0, 0 |
| `m2-rate256`, 1 s | 16 | 32 | 16 | |
| `m3-live`, 2 s | 17 | 29 | 15 | 5, 0 |

These 17 are the cells known from M4; both scans of `m3-live` find one more.

Live, RTL-SDR Blog V4 at 40.2 dB, 2.4 MS/s, E-GSM 900 in 18 hops, one run each:
`cargo run --release -p cellscope-cli --features rtlsdr --example live_scan -- egsm900 40.2 [--all]`
(since M7: `cellscope scan [--all-channels]`).

| Channels decoded | Survey | Whole scan | Samples lost | Largest resident memory | Cells |
|---|---|---|---|---|---|
| 25 candidates in 12 hops | 5.8 s | 32.7 s | 0 | 132 MB | 14 |
| all 174 in 18 hops | 5.7 s | 68.9 s | 0 | 131 MB | 15 |

With the M7 command line tool, one run each: 30.9 s for 30 candidates, 39.8 s for 39.

Cancelling a live scan at ten moments between 0.1 and 9.6 s: 56 to 382 ms, median
259 ms. The receiver takes about 200 ms to tune, 4 ms to start, 1 to 8 ms to stop
and 37 ms to close (15 restarts, temporary program); none of this can be
interrupted.

## 2026-12-23, M4: BCCH blocks

Apple M1 Pro, macOS 27.2, Rust 1.100.1. Synthetic carrier at 2.4 MS/s, 400 trials
per line, each with other octets, noise, timing and BSIC, and one
synchronisation burst before the block:
`cargo test --release -p cellscope-gsm --test broadcast -- --ignored --nocapture`.
No trial gave wrong octets.

| Es/N0 | SCH decoded | Block decoded |
|---|---|---|
| 0 dB | 87.5 % | 25.8 % |
| 1 dB | 98.8 % | 71.5 % |
| 2 dB | 99.8 % | 94.8 % |
| 3 dB | 99.8 % | 99.0 % |
| 4 dB to 40 dB | 100 % | 100 % |

A block without a decoded SCH burst counts as lost. Also 100 %: offsets of ±5 and
±15 kHz at 8 dB; an echo as strong as the first path after 0.5, 1, 1.5, 2 and 4
symbols at 12 dB. The channel is constant during a burst; fading was not
simulated.

Choices that were measured:

| Variant | Blocks at 1 dB | at 2 dB | Equal echo after 4 symbols, 12 dB | Recordings |
|---|---|---|---|---|
| **Position from the SCH as it is, 5 taps** | **286** | **379** | **400** | **249 of 379** |
| Position searched ±1 symbol | 272 | 368 | 400 | 246 |
| searched ±2 symbols | 268 | 368 | 400 | 247 |
| searched ±2 symbols, 4 taps | 312 | 390 | 85 | not measured |
| searched ±2 symbols, 6 taps | 201 | 346 | 400 | not measured |

Four taps gain about half a decibel without echoes and lose blocks with long
ones. The number of taps was changed for the SCH too.

## 2026-12-22, M3: synchronisation

Same machine and toolchain as below. Success rates are properties of the
algorithm, not of the machine.

Synthetic bursts at 2.4 MS/s, 400 trials per line, each with other data, noise,
timing, BSIC and frame number:
`cargo test --release -p cellscope-gsm --test synchronisation -- --ignored --nocapture`.
Es/N0 is energy per symbol over noise density. No trial gave a wrong result.

| Es/N0 | FCCH found | SCH decoded | Frequency error, rms | Timing error, rms (symbols) |
|---|---|---|---|---|
| −2 dB | 35 % | 21 % | 130 Hz | 0.20 |
| 0 dB | 95 % | 90.5 % | 92 Hz | 0.14 |
| 2 dB | 100 % | 99.5 % | 66 Hz | 0.10 |
| 4 dB | 100 % | 100 % | 50 Hz | 0.07 |
| 8 dB | 100 % | 100 % | 29 Hz | 0.04 |
| 20 dB | 100 % | 100 % | 7 Hz | 0.01 |

- Frequency offset at 8 dB: 100 % from −15 to +15 kHz; at ±20 kHz, the limit
  of the search, 0 % and 67 %.
- An echo as strong as the first path at 12 dB: 100 % at 0.5, 1, 1.5, 2 and 4
  symbols. At 3 symbols 0 %: with the phase used it cancels the FCCH tone.

Channel filter, bursts decoded in seven recordings (`m2-egsm-*`), 14 cells:

| −6 dB cut-off | 80 kHz | **90 kHz** | 100 kHz | 110 kHz | 120 kHz |
|---|---|---|---|---|---|
| Bursts | 226 | **246** | 243 | 229 | 220 |

Computing: the resampler takes 17.4 MS/s of input (180 taps,
`cargo bench -p cellscope-dsp resample`). Everything from capture to BSIC takes
about 0.2 s per carrier and second of capture, on one core.

## 2026-12-22, M2

Apple M1 Pro (8 cores, on battery), macOS 27.2, Rust 1.100.1, commit `a17aa04`,
`cargo bench -p cellscope-dsp`. One thread, 65 536 samples per iteration, 100
iterations, median.

| Block | Throughput |
|---|---|
| Power spectrum, Hann, half overlap, 512 points | 200 MS/s |
| same, 2048 points (survey default) | 174 MS/s |
| same, 8192 points | 122 MS/s |
| Frequency shift | 146 MS/s |
| FIR, 101 taps | 12.4 MS/s |
| FIR, 101 taps, decimation by 4 | 50 MS/s |
| FIR, 101 taps, decimation by 8 | 99 MS/s |

At the capture rate of 2.4 MS/s, each block uses a small part of one core, so
none has been optimised.
