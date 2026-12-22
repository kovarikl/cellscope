//! A synthetic GSM band: GMSK carriers, tones, noise and a DC offset, received
//! like a radio band.
//!
//! The carriers are continuous GMSK with random data (TS 45.004 V19.0.0 §2.1,
//! §2.4 to §2.6): right for their spectrum, but without bursts or channels, so
//! nothing can be decoded from them.

use std::f64::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

use cellscope_core::Frequency;
use cellscope_sdr::synthetic::Scene;
use cellscope_sdr::{
    AppliedConfig, IqSource, ReadInfo, Sample, SourceCapabilities, SourceError, StreamConfig,
    SyntheticSource, TuningCapabilities,
};

/// TS 45.004 §2.1.
const SYMBOL_RATE_HZ: f64 = 1_625_000.0 / 6.0;
/// TS 45.004 §2.4.
const BT: f64 = 0.3;

/// A continuously transmitted carrier.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GmskCarrier {
    pub(crate) frequency: Frequency,
    /// Mean square of the complex signal; 1.0 is full scale.
    pub(crate) power: f64,
    /// Selects the data.
    pub(crate) seed: u64,
}

/// A [`SyntheticSource`] with carriers and a DC offset on top.
pub(crate) struct GsmBandSource {
    inner: SyntheticSource,
    capabilities: SourceCapabilities,
    carriers: Vec<GmskCarrier>,
    dc: Sample,
    /// Gain of carriers up to 0.8 sample rates off, or 0 for ideal filters.
    alias_gain: f64,
    pulse: PhasePulse,
    active: Vec<Modulator>,
}

impl GsmBandSource {
    pub(crate) fn new(scene: Scene, carriers: Vec<GmskCarrier>) -> Self {
        let inner = SyntheticSource::new(scene);
        Self {
            capabilities: inner.capabilities().clone(),
            inner,
            carriers,
            dc: Sample::default(),
            alias_gain: 0.0,
            pulse: PhasePulse::new(),
            active: Vec::new(),
        }
    }

    /// Adds a DC offset, like that of a real receiver.
    pub(crate) fn with_dc(mut self, dc: Sample) -> Self {
        self.dc = dc;
        self
    }

    /// Lets carriers from just outside the band fold into it, attenuated by
    /// this much, like the filter of a real receiver.
    pub(crate) fn with_aliases(mut self, rejection_db: f64) -> Self {
        self.alias_gain = 10.0_f64.powf(-rejection_db / 10.0);
        self
    }

    /// Restricts tuning to one centre, like a recording.
    pub(crate) fn fixed_at(mut self, center: Frequency) -> Self {
        self.capabilities.tuning = TuningCapabilities::fixed(center);
        self
    }
}

impl IqSource for GsmBandSource {
    fn capabilities(&self) -> &SourceCapabilities {
        &self.capabilities
    }

    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        let applied = self.inner.configure(config)?;
        let rate_hz = applied.sample_rate_hz;
        self.active = self
            .carriers
            .iter()
            .filter_map(|c| {
                let offset_hz = c.frequency.offset_from(config.center_frequency)? as f64;
                // Practically the whole spectrum lies inside the received band
                // (41 dB down 250 kHz from the carrier): no partial aliasing.
                let edge_hz = rate_hz / 2.0;
                let gain = if offset_hz.abs() + 250_000.0 < edge_hz {
                    1.0
                } else if (edge_hz..0.8 * rate_hz).contains(&offset_hz.abs()) {
                    self.alias_gain
                } else {
                    0.0
                };
                // Sampling folds an offset beyond the band by itself.
                (gain > 0.0).then_some(Modulator {
                    offset_norm: offset_hz / rate_hz,
                    symbols_per_sample: SYMBOL_RATE_HZ / rate_hz,
                    amplitude: (c.power * gain).sqrt(),
                    seed: c.seed,
                    symbol: 0,
                    turns: 0,
                })
            })
            .collect();
        Ok(applied)
    }

    fn start(&mut self) -> Result<(), SourceError> {
        for m in &mut self.active {
            (m.symbol, m.turns) = (0, 0);
        }
        self.inner.start()
    }

    fn read(&mut self, buf: &mut [Sample], timeout: Duration) -> Result<ReadInfo, SourceError> {
        let info = self.inner.read(buf, timeout)?;
        for (n, sample) in (info.first_sample..).zip(&mut buf[..info.samples]) {
            *sample += self.dc;
            for m in &mut self.active {
                *sample += m.sample(n as f64, &self.pulse);
            }
        }
        Ok(info)
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.inner.stop()
    }
}

struct Modulator {
    offset_norm: f64,
    symbols_per_sample: f64,
    amplitude: f64,
    seed: u64,
    /// Symbols before this one have completed their phase change.
    symbol: u64,
    /// Sum of the completed symbols, in quarter turns modulo 4.
    turns: i64,
}

impl Modulator {
    fn sample(&mut self, n: f64, pulse: &PhasePulse) -> Sample {
        let time = n * self.symbols_per_sample;
        while self.symbol as f64 + PhasePulse::REACH < time {
            self.turns = (self.turns + self.data(self.symbol)).rem_euclid(4);
            self.symbol += 1;
        }
        let mut quarter_turns = self.turns as f64;
        let mut i = self.symbol;
        while (i as f64) - PhasePulse::REACH < time {
            quarter_turns += self.data(i) as f64 * pulse.at(time - i as f64);
            i += 1;
        }
        // §2.5: modulating index 1/2, a quarter turn per symbol.
        let phase = TAU * (self.offset_norm * n).fract() + FRAC_PI_2 * quarter_turns;
        let (sin, cos) = phase.sin_cos();
        Sample::new((self.amplitude * cos) as f32, (self.amplitude * sin) as f32)
    }

    /// Random +1 or -1 for symbol `i` (one `SplitMix64` output step).
    fn data(&self, i: u64) -> i64 {
        let mut z = (self.seed << 40 ^ i).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        if (z ^ (z >> 31)) & 1 == 0 { 1 } else { -1 }
    }
}

/// The integral of the filtered frequency pulse g = h * rect (§2.4), rising
/// from 0 to 1 around time 0 (in symbols).
struct PhasePulse(Vec<f64>);

impl PhasePulse {
    /// Beyond this distance the pulse is 0 or 1 to within 1e-8.
    const REACH: f64 = 3.0;
    const STEPS: usize = 256;

    fn new() -> Self {
        let delta = 2.0_f64.ln().sqrt() / (TAU * BT);
        let step = 1.0 / Self::STEPS as f64;
        let len = 6 * Self::STEPS + 1;
        let time = |i: usize| i as f64 * step - Self::REACH;
        // Running integrals: of the Gaussian h, then of h * rect.
        let gauss = |t: f64| (-t * t / (2.0 * delta * delta)).exp() / (TAU.sqrt() * delta);
        let mut sum = 0.0;
        let step_response: Vec<f64> = (0..len)
            .map(|i| {
                sum += gauss(time(i)) * step;
                sum
            })
            .collect();
        let half = Self::STEPS / 2;
        let at = |i: usize| step_response.get(i).copied().unwrap_or(1.0);
        let mut phase = 0.0;
        Self(
            (0..len)
                .map(|i| {
                    let earlier = i.checked_sub(half).map_or(0.0, at);
                    phase += (at(i + half) - earlier) * step;
                    phase
                })
                .collect(),
        )
    }

    fn at(&self, time: f64) -> f64 {
        let x = (time + Self::REACH) * Self::STEPS as f64;
        if x <= 0.0 {
            return 0.0;
        }
        let i = x as usize;
        match self.0.get(i..i + 2) {
            Some(&[a, b]) => a + (b - a) * x.fract(),
            _ => 1.0,
        }
    }
}
