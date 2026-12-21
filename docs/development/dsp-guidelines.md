# DSP guidelines

Applies to `cellscope-dsp` (M2+) and `cellscope-gsm::phy` (M3+). The
`dsp-review` skill checks code against this list.

## Representation

- Samples: `num_complex::Complex<f32>` with I = real, Q = imaginary.
  Full-scale is ±1.0 after conversion. Document if a function assumes a
  different scale.
- Conversion from `cu8`: `(x - c) / s` per component with offset `c` and
  scale `s` documented in one place. Whether `c` = 127.5 or 127.4/128 (as
  various tools use) is an M1 open question; pick one, test it, and record
  why.
- Accumulate in `f64` where sums run over many samples (power averaging,
  long correlations); store in `f32`.
- Frequencies: integer Hz (`Frequency`) at API boundaries; `f64` Hz or
  normalised frequency (cycles/sample) inside DSP, named `*_hz` or
  `*_norm`.
- Power: linear power in variables named `*_power`, decibels in `*_db`;
  say what the reference is (dBFS, relative to noise floor). Uncalibrated
  receivers report relative values only.

## Correctness

- State the sample rate every function assumes, or take it as a parameter.
  No hidden global rates.
- Windowing, FFT size, overlap and averaging are parameters with documented
  defaults; FFT bin ↔ frequency mapping (including `fftshift`) has a test.
- Filters: document type, length, cut-off (Hz and normalised), passband
  ripple target; test frequency response at a few points.
- Phase continuity across buffer boundaries for NCOs/mixers: test with a
  buffer split at an arbitrary point.
- Tolerances in tests are derived (e.g. from bin width or SNR), written in a
  comment, never chosen to make a test pass.
- No `as` casts without justification (cast lints are on). Watch `usize →
  f32` for indices above 2^24.

## Performance

- Hot loops over slices, no allocation per sample or per buffer; reuse
  scratch buffers owned by the processing struct.
- Plan FFTs once (`rustfft::FftPlanner`), reuse.
- Optimise only with a benchmark showing the need; keep a simple reference
  implementation to test the optimised one against.
