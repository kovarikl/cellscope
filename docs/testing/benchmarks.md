# Benchmarks

Only measured numbers. Add machine, toolchain, commit and command to each set.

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
