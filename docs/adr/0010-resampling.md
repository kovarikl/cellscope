# 0010 — Resampling to the GSM symbol rate

- Status: Accepted
- Date: 2026-12-22

## Context

GSM demodulation wants a whole number of samples per symbol; the symbol rate
is 1625/6 kHz (TS 45.004 §2.1). Capture rates are not multiples of it: 2.4 and
2.56 MS/s so far, and devices apply rates that are not exactly the ones asked
for (`AppliedConfig::sample_rate_hz` is fractional). Two options were open:

- (a) capture at a multiple of the symbol rate, using the resampler in the
  RTL2832U;
- (b) capture at any rate and resample in software.

## Decision

Option (b). `cellscope_dsp::Resampler` converts from any rate to any rate that
is not higher. It evaluates one windowed-sinc low-pass filter, tabulated in 256
phases per input sample, at each output instant, and uses the nearest phase.
The channel filter and the rate conversion are therefore one filter.

`cellscope_gsm::phy::ChannelSelector` shifts a carrier to 0 Hz and resamples
to exactly four samples per symbol.

- Output instants are computed from the output index, so timing does not drift.
- The filter delay is compensated: output `m` is the input at time
  `m * input_rate / output_rate`. Positions map back to the capture directly.
- The nearest phase is at most 1/512 input samples off: an error 64 dB below
  a component at a twentieth of the input rate (120 kHz at 2.4 MS/s). An
  8-bit receiver is noisier than that.

## Consequences

- Recordings and live captures at any rate take the same path.
- No rational ratio is needed (2.4 MS/s would be 65/144; 2.56 MS/s 325/768).
- Survey and decoding can share one capture rate.
- Each carrier costs one shift and one filter at the capture rate. Decoding
  many carriers of one capture at once might favour a channeliser; decide in
  M6 with measurements.

## Alternatives considered

- **(a) Device rate.** Would not help with existing recordings or other
  devices, would tie the survey to GSM, and the applied rate is still not
  exact.
- **Rational L/M resampler.** Needs a ratio per rate and does not cover
  fractional applied rates.
- **Decimate, then interpolate linearly.** Cheaper, but a second source of
  error to budget. Not needed: see the benchmark.
