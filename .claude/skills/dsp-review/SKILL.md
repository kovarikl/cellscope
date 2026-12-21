---
name: dsp-review
description: Review Cellscope DSP or GSM physical-layer code (sample conversion, FFT/PSD, filters, mixing, resampling, synchronisation, demodulation) for numerical correctness, units, performance hazards and test adequacy. Use before declaring DSP work done or when asked to review signal-processing code.
---

# DSP review

Review against `docs/development/dsp-guidelines.md`. For each finding give
file:line, the problem, a concrete failure case, and a fix.

Checklist:

1. **Units and scale.** Every frequency, rate, power and gain variable has a
   unit in its name or doc. Sample rate is a parameter, not assumed.
   Full-scale convention stated. dB vs linear never mixed.
2. **Indexing and frequency mapping.** FFT bin ↔ Hz (including shift and
   negative frequencies) is tested. Off-by-one at buffer and band edges.
3. **Numerics.** Accumulation precision (f64 for long sums), catastrophic
   cancellation, `usize → f32` above 2^24, NaN/inf on zero power (log of
   zero), division by zero, phase wrapping.
4. **State across buffers.** NCO phase, filter history, decimator phase and
   sample-index bookkeeping survive arbitrary buffer splits (a test splits
   at an odd position). Discontinuity markers reset state.
5. **Casts.** Each `as` or lossy conversion is justified.
6. **Performance.** No allocation in per-sample or per-buffer hot paths; FFT
   plans reused; no needless copies; bounds checks hoisted where it matters
   (only with a benchmark).
7. **Tests.** Tolerances derived and explained; seeded randomness; at least
   one independent reference (hand-computed or external) for anything
   standards-derived; impairment coverage (noise, frequency offset, timing
   offset) appropriate to the milestone.
8. **Boundaries.** No GSM constants in `cellscope-dsp`; no device types in
   DSP or GSM code.

Finish with a verdict: blocking issues, non-blocking issues, and what the
review could not check (e.g. needs hardware or a benchmark run).
