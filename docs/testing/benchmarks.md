# Benchmarks

Only measured numbers. Add machine, toolchain, commit and command to each set.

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
