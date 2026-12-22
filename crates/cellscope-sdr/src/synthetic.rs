//! A deterministic synthetic source: a scene of carriers and noise that is
//! received like a radio band, i.e. relative to the tuned centre frequency.
//!
//! It produces unmodulated tones, not GSM signals, and says nothing about
//! decoding.

use core::f64::consts::TAU;
use std::time::Duration;

use cellscope_core::{Frequency, FrequencyRange};

use crate::capabilities::{GainCapabilities, SampleFormat, SourceCapabilities, TuningCapabilities};
use crate::config::{AppliedConfig, StreamConfig};
use crate::error::SourceError;
use crate::lifecycle::Lifecycle;
use crate::sample::Sample;
use crate::source::{IqSource, ReadInfo};

/// Highest sample rate the generator accepts.
const MAX_SAMPLE_RATE_HZ: u32 = 100_000_000;

/// An unmodulated carrier at an absolute frequency, phase 0 at stream start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    /// Carrier frequency.
    pub frequency: Frequency,
    /// Magnitude of the complex tone; 1.0 is full scale.
    pub amplitude: f32,
}

/// What a [`SyntheticSource`] receives.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// Centre frequencies that can be tuned.
    pub tuning: FrequencyRange,
    /// Carriers. One is received if it lies less than half the sample rate
    /// away from the tuned centre; there is no aliasing and no filter slope.
    pub tones: Vec<Tone>,
    /// Root mean square magnitude of complex white Gaussian noise.
    pub noise_rms: f32,
    /// Noise seed. Equal scenes and configurations give equal samples.
    pub seed: u64,
    /// Samples per stream, or `None` for an endless stream.
    pub length: Option<u64>,
}

/// Generates the samples of a [`Scene`] as fast as they are read (it is not
/// paced to real time).
#[derive(Debug)]
pub struct SyntheticSource {
    scene: Scene,
    capabilities: SourceCapabilities,
    lifecycle: Lifecycle,
    oscillators: Vec<Oscillator>,
    noise: SplitMix64,
    position: u64,
}

impl SyntheticSource {
    /// Creates a source that receives `scene`.
    #[must_use]
    pub fn new(scene: Scene) -> Self {
        let capabilities = SourceCapabilities {
            tuning: TuningCapabilities::new(vec![scene.tuning]),
            sample_rates_hz: vec![1..=MAX_SAMPLE_RATE_HZ],
            gain: GainCapabilities::default(),
            native_format: SampleFormat::Cf32Le,
            correction_ppm: None,
        };
        Self {
            noise: SplitMix64(scene.seed),
            scene,
            capabilities,
            lifecycle: Lifecycle::default(),
            oscillators: Vec::new(),
            position: 0,
        }
    }
}

impl IqSource for SyntheticSource {
    fn capabilities(&self) -> &SourceCapabilities {
        &self.capabilities
    }

    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        self.lifecycle.ensure_stopped()?;
        self.capabilities.check(config)?;
        self.oscillators = self
            .scene
            .tones
            .iter()
            .filter_map(|tone| {
                Oscillator::new(tone, config.center_frequency, config.sample_rate_hz)
            })
            .collect();
        let applied = AppliedConfig {
            center_frequency: config.center_frequency,
            sample_rate_hz: f64::from(config.sample_rate_hz),
            gain: None,
            correction_ppm: 0,
        };
        self.lifecycle.configured(applied.clone());
        Ok(applied)
    }

    fn start(&mut self) -> Result<(), SourceError> {
        self.lifecycle.start()?;
        self.position = 0;
        self.noise = SplitMix64(self.scene.seed);
        for oscillator in &mut self.oscillators {
            oscillator.phase = 0;
        }
        Ok(())
    }

    fn read(&mut self, buf: &mut [Sample], _timeout: Duration) -> Result<ReadInfo, SourceError> {
        self.lifecycle.ensure_running()?;
        let available = self
            .scene
            .length
            .map_or(u64::MAX, |length| length - self.position);
        let samples = usize::try_from(available).map_or(buf.len(), |n| n.min(buf.len()));
        if samples == 0 && !buf.is_empty() {
            return Err(SourceError::EndOfStream);
        }
        for sample in &mut buf[..samples] {
            *sample = if self.scene.noise_rms > 0.0 {
                self.noise.complex_gaussian() * self.scene.noise_rms
            } else {
                Sample::default()
            };
            for oscillator in &mut self.oscillators {
                *sample += oscillator.next();
            }
        }
        let info = ReadInfo {
            samples,
            first_sample: self.position,
            discontinuity: None,
        };
        self.position = info.end_sample();
        Ok(info)
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.lifecycle.stop();
        Ok(())
    }
}

/// A complex oscillator with an exact phase. The phase advances in integer
/// units of 1/`rate` cycles, so it never drifts and does not depend on how a
/// stream is split into reads.
#[derive(Debug, Clone, Copy)]
struct Oscillator {
    amplitude: f32,
    /// Phase advance per sample, in 0..rate.
    step: u32,
    /// Current phase, in 0..rate.
    phase: u32,
    rate: u32,
}

impl Oscillator {
    /// `None` if the tone lies outside the received bandwidth.
    fn new(tone: &Tone, center: Frequency, rate: u32) -> Option<Self> {
        let offset_hz = tone.frequency.offset_from(center)?;
        if offset_hz.unsigned_abs() * 2 >= u64::from(rate) {
            return None;
        }
        Some(Self {
            amplitude: tone.amplitude,
            step: u32::try_from(offset_hz.rem_euclid(i64::from(rate))).ok()?,
            phase: 0,
            rate,
        })
    }

    fn next(&mut self) -> Sample {
        let (sin, cos) = (TAU * f64::from(self.phase) / f64::from(self.rate)).sin_cos();
        // Below 2^32 because rate <= MAX_SAMPLE_RATE_HZ.
        self.phase = (self.phase + self.step) % self.rate;
        Sample::new(narrow(cos), narrow(sin)) * self.amplitude
    }
}

/// Rounds a small `f64` to `f32`; the precision loss is intended.
#[allow(clippy::cast_possible_truncation)]
const fn narrow(x: f64) -> f32 {
    x as f32
}

/// The `SplitMix64` generator (Steele, Lea, Flood 2014; public-domain
/// reference by S. Vigna). Not cryptographic. In-tree because it is a few
/// lines and fixes the sequence of every seed for good.
#[derive(Debug, Clone)]
struct SplitMix64(u64);

impl SplitMix64 {
    const fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in (0, 1]: 53 random bits, shifted off zero for the logarithm.
    fn next_unit(&mut self) -> f64 {
        // At most 2^53, which f64 represents exactly.
        #[allow(clippy::cast_precision_loss)]
        let numerator = ((self.next_u64() >> 11) + 1) as f64;
        numerator / 9_007_199_254_740_992.0
    }

    /// Circular complex Gaussian with unit mean square (Box-Muller).
    fn complex_gaussian(&mut self) -> Sample {
        let magnitude = (-self.next_unit().ln()).sqrt();
        let (sin, cos) = (TAU * self.next_unit()).sin_cos();
        Sample::new(narrow(magnitude * cos), narrow(magnitude * sin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 1_000_000;

    fn mhz(v: u64) -> Frequency {
        Frequency::from_mhz(v).unwrap()
    }

    fn scene(tones: Vec<Tone>, noise_rms: f32) -> Scene {
        Scene {
            tuning: FrequencyRange::new(mhz(900), mhz(1000)).unwrap(),
            tones,
            noise_rms,
            seed: 1,
            length: None,
        }
    }

    fn capture(scene: Scene, center: Frequency, splits: &[usize]) -> Vec<Sample> {
        let mut source = SyntheticSource::new(scene);
        source.configure(&StreamConfig::new(center, RATE)).unwrap();
        source.start().unwrap();
        let mut out = Vec::new();
        for &n in splits {
            let mut buf = vec![Sample::default(); n];
            assert_eq!(source.read(&mut buf, Duration::ZERO).unwrap().samples, n);
            out.extend(buf);
        }
        out
    }

    fn assert_close(a: &[Sample], b: &[Sample]) {
        assert_eq!(a.len(), b.len());
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            // sin/cos of exact quarter turns are within 1e-15; f32 rounding
            // dominates.
            assert!((x - y).norm() < 1e-6, "sample {i}: {x} vs {y}");
        }
    }

    #[test]
    fn tones_follow_the_tuned_centre() {
        let tone = Tone {
            frequency: Frequency::from_hz(947_250_000),
            amplitude: 0.5,
        };
        let c = Sample::new;
        // +rate/4 above the centre: +90 degrees per sample.
        let up = [c(0.5, 0.0), c(0.0, 0.5), c(-0.5, 0.0), c(0.0, -0.5)];
        assert_close(&capture(scene(vec![tone], 0.0), mhz(947), &[4]), &up);
        // -rate/4 below the centre: the conjugate.
        let down = up.map(|s| s.conj());
        let center = Frequency::from_hz(947_500_000);
        assert_close(&capture(scene(vec![tone], 0.0), center, &[4]), &down);
        // Outside the received bandwidth: silence.
        let silence = [Sample::default(); 4];
        assert_close(&capture(scene(vec![tone], 0.0), mhz(950), &[4]), &silence);
    }

    #[test]
    fn output_does_not_depend_on_read_sizes() {
        let tones = vec![
            Tone {
                frequency: Frequency::from_hz(947_123_457),
                amplitude: 0.3,
            },
            Tone {
                frequency: Frequency::from_hz(946_900_001),
                amplitude: 0.2,
            },
        ];
        let whole = capture(scene(tones.clone(), 0.1), mhz(947), &[1000]);
        let split = capture(scene(tones, 0.1), mhz(947), &[1, 7, 500, 492]);
        assert_eq!(whole, split);
    }

    #[test]
    fn splitmix64_matches_published_sequence() {
        // Vector set RNG-SPLITMIX-1 (docs/testing/validation.md).
        let mut rng = SplitMix64(1_234_567);
        let expected = [
            6_457_827_717_110_365_317,
            3_203_168_211_198_807_973,
            9_817_491_932_198_370_423,
            4_593_380_528_125_082_431,
            16_408_922_859_458_223_821,
        ];
        assert_eq!([(); 5].map(|()| rng.next_u64()), expected);
    }

    #[test]
    fn noise_has_the_requested_statistics() {
        const N: usize = 100_000;
        let samples = capture(scene(vec![], 0.2), mhz(950), &[N]);
        let n = 100_000.0_f64;
        let (mut mean, mut power, mut i_power, mut iq) = ([0.0; 2], 0.0, 0.0, 0.0);
        for s in &samples {
            let (re, im) = (f64::from(s.re), f64::from(s.im));
            mean = [mean[0] + re / n, mean[1] + im / n];
            power += (re * re + im * im) / n;
            i_power += re * re / n;
            iq += re * im / n;
        }
        // P = 0.04. Standard errors: power P/sqrt(n) = 1.3e-4 (exponential
        // distribution), I power P/sqrt(2n) = 0.9e-4, I*Q P/2/sqrt(n) =
        // 0.6e-4, means sqrt(P/2/n) = 4.5e-4. Bounds are five of them.
        assert!((power - 0.04).abs() < 6.5e-4, "power {power}");
        assert!((i_power - 0.02).abs() < 4.5e-4, "I power {i_power}");
        assert!(iq.abs() < 3.2e-4, "I/Q correlation {iq}");
        assert!(mean.iter().all(|m| m.abs() < 2.3e-3), "mean {mean:?}");
    }

    #[test]
    fn seeds_select_different_noise() {
        let a = scene(vec![], 0.1);
        let b = Scene {
            seed: 2,
            ..a.clone()
        };
        assert_ne!(capture(a, mhz(950), &[16]), capture(b, mhz(950), &[16]));
    }
}
