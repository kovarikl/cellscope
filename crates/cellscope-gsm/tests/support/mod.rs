//! A synthetic broadcast carrier: TDMA frames with frequency correction,
//! synchronisation and other bursts, GMSK-modulated, with impairments.
//!
//! Written from TS 45.002, 45.003, 45.004 and 44.018 V19.0.0 without using
//! code or constants of the crate, so that an error in one does not hide in
//! the other. It is still by the same author: conformance rests on the vectors
//! in `docs/testing/validation.md`.
//!
//! Timeslot 0 carries the real FCCH, SCH and BCCH pattern, with random or given
//! BCCH payloads. All other bursts have random bits between their tails. The phase is random for each burst, and
//! the carrier keeps transmitting through the guard periods.

use std::f64::consts::{FRAC_PI_2, TAU};

use cellscope_dsp::Sample;

/// TS 45.004 §2.1.
pub(crate) const SYMBOL_RATE_HZ: f64 = 1_625_000.0 / 6.0;

/// TS 45.002 §5.2.5 Table 5.2.5-3.
const TRAINING: &str = "1011100101100010000001000000111100101101010001010111011000011011";

/// TS 45.002 §5.2.3.1 Table 5.2.3a.
const NORMAL_TRAINING: [&str; 8] = [
    "00100101110000100010010111",
    "00101101110111100010110111",
    "01000011101110100100001110",
    "01000111101101000100011110",
    "00011010111001000001101011",
    "01001110101100000100111010",
    "10100111110110001010011111",
    "11101111000100101110111100",
];

/// What is received.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Scene {
    pub(crate) sample_rate_hz: f64,
    /// Where the carrier should be, relative to the centre of the capture.
    pub(crate) carrier_hz: f64,
    /// How far it is from there.
    pub(crate) error_hz: f64,
    /// Start of the first frame, in symbols from the first sample.
    pub(crate) delay_symbols: f64,
    /// Energy per symbol over noise density. `f64::INFINITY`: no noise.
    pub(crate) es_n0_db: f64,
    /// Echo: delay in symbols and complex amplitude relative to the first path.
    pub(crate) echo: Option<(f64, Sample)>,
    pub(crate) bsic: u8,
    pub(crate) first_frame: u32,
    pub(crate) seed: u64,
    /// BCCH payloads for successive 51-multiframes, over and over. Empty:
    /// random ones.
    pub(crate) messages: &'static [[u8; 23]],
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            sample_rate_hz: 2.4e6,
            carrier_hz: 300e3,
            error_hz: 0.0,
            delay_symbols: 60.0,
            es_n0_db: 20.0,
            echo: None,
            bsic: 43,
            first_frame: 51 * 7,
            seed: 1,
            messages: &[],
        }
    }
}

impl Scene {
    /// Generates the first `symbols` symbol periods.
    pub(crate) fn render(&self, symbols: f64) -> Vec<Sample> {
        let mut random = Random(self.seed);
        let slots = 2 + ((symbols + self.delay_symbols) / 156.25) as usize;
        // One slot more, before the first frame.
        let bursts: Vec<Burst> = (0..=slots)
            .map(|i| Burst::new(self.slot_bits(i, &mut random), TAU * random.uniform()))
            .collect();
        let pulse = Pulse::new();
        let signal = |time: f64| {
            // Bursts change in the middle of the 8.25 symbol guard period.
            let slot = ((time + 4.125) / 156.25).floor();
            let burst = &bursts[(slot + 1.0).max(0.0) as usize];
            burst.phase(time - slot * 156.25, &pulse)
        };

        let count = (symbols / SYMBOL_RATE_HZ * self.sample_rate_hz) as usize;
        // Noise power in the sampled bandwidth, for a signal power of 1.
        let noise = 10.0_f64.powf(-self.es_n0_db / 10.0) * self.sample_rate_hz / SYMBOL_RATE_HZ;
        // Peaks stay below full scale for usual noise; f32 does not clip.
        (0..count)
            .map(|n| {
                let seconds = n as f64 / self.sample_rate_hz;
                let time = seconds * SYMBOL_RATE_HZ - self.delay_symbols;
                let carrier = TAU * ((self.carrier_hz + self.error_hz) * seconds).fract();
                let mut x = polar(signal(time) + carrier);
                if let Some((delay, gain)) = self.echo {
                    x += gain * polar(signal((time - delay).max(-160.0)) + carrier);
                }
                x + random.gaussian() * (noise / 2.0).sqrt() as f32
            })
            .collect()
    }

    /// The octets of the BCCH block in the 51-multiframe of `frame`.
    pub(crate) fn payload(&self, frame: u32) -> [u8; 23] {
        if !self.messages.is_empty() {
            return self.messages[(frame / 51) as usize % self.messages.len()];
        }
        let mut random = Random(self.seed ^ u64::from(frame / 51) << 32 ^ 0xBCC4);
        std::array::from_fn(|_| (random.next() >> 56) as u8)
    }

    /// Bits of the burst in slot `i`, where slot 1 starts the first frame.
    fn slot_bits(&self, i: usize, random: &mut Random) -> [u8; 148] {
        let mut bits: [u8; 148] = std::array::from_fn(|_| (random.next() >> 63) as u8);
        for tail in [0..3, 145..148] {
            bits[tail].fill(0);
        }
        if i % 8 == 1 {
            // TS 45.002 §4.3.3: the last frame number is 2 715 647.
            let frame = (self.first_frame + (i / 8) as u32) % 2_715_648;
            // TS 45.002 clause 7 Table 3.
            match frame % 51 {
                0 | 10 | 20 | 30 | 40 => bits = [0; 148],
                1 | 11 | 21 | 31 | 41 => bits = synchronisation_burst(self.bsic, frame),
                t3 @ 2..=5 => {
                    let block = broadcast_block(self.payload(frame));
                    let training = NORMAL_TRAINING[usize::from(self.bsic % 8)];
                    bits = normal_burst(&block[t3 as usize - 2], training);
                }
                _ => {}
            }
        }
        bits
    }
}

/// TS 45.002 §5.2.5 with the block of TS 45.003 §4.7.
fn synchronisation_burst(bsic: u8, frame: u32) -> [u8; 148] {
    // TS 44.018 Figure 9.1.30a.1 as a list of fields, most significant bit
    // first, that fill the octets from bit 8 down.
    let t3_prime = (frame % 51 - 1) / 10;
    let mut figure = Vec::new();
    for (value, width) in [
        (u32::from(bsic), 6),
        (frame / 1326, 11),
        (frame % 26, 5),
        (t3_prime, 3),
    ] {
        figure.extend((0..width).rev().map(|i| (value >> i & 1) as u8));
    }
    // Bit 1 of each octet is sent first. The last octet has bit 1 only.
    let mut u: Vec<u8> = figure
        .chunks(8)
        .flat_map(|o| o.iter().rev().copied())
        .collect();

    // Parity: d(0) D^34 + ... + p(9) divided by the generator must leave all
    // ones. Long division on a list of coefficients.
    let generator = [1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1];
    let mut rest = u.clone();
    rest.resize(35, 0);
    for i in 0..25 {
        if rest[i] == 1 {
            for (r, g) in rest[i..].iter_mut().zip(generator) {
                *r ^= g;
            }
        }
    }
    u.extend(rest[25..].iter().map(|r| r ^ 1));
    u.extend([0; 4]);

    let u = |k: usize, delay: usize| if k < delay { 0 } else { u[k - delay] };
    let coded = (0..39).flat_map(|k| {
        let e = u(k, 0) ^ u(k, 3) ^ u(k, 4);
        [e, e ^ u(k, 1)]
    });
    let coded: Vec<u8> = coded.collect();
    let training = TRAINING.bytes().map(|b| b - b'0');
    let burst = [0; 3].into_iter().chain(coded[..39].iter().copied());
    let burst = burst.chain(training).chain(coded[39..].iter().copied());
    let burst: Vec<u8> = burst.chain([0; 3]).collect();
    burst.try_into().unwrap()
}

/// Coded bits of the four bursts of a BCCH block (TS 45.003 §4.1).
fn broadcast_block(payload: [u8; 23]) -> [[u8; 114]; 4] {
    // Bit 1 of each octet is sent first (TS 44.004 §7.10).
    let mut u: Vec<u8> = payload
        .iter()
        .flat_map(|octet| (0..8).map(move |bit| octet >> bit & 1))
        .collect();
    // Fire code: long division on lists of coefficients, by the product of the
    // two factors.
    let mut generator = [0; 41];
    for a in [0, 23] {
        for b in [0, 14, 17] {
            generator[a + b] ^= 1;
        }
    }
    let mut rest = u.clone();
    rest.resize(224, 0);
    for i in 0..184 {
        if rest[i] == 1 {
            for (r, g) in rest[i..].iter_mut().zip(generator) {
                *r ^= g;
            }
        }
    }
    u.extend(rest[184..].iter().map(|r| r ^ 1));
    u.extend([0; 4]);

    let u = |k: usize, delay: usize| if k < delay { 0 } else { u[k - delay] };
    let coded = (0..228).flat_map(|k| {
        let c = u(k, 0) ^ u(k, 3) ^ u(k, 4);
        [c, c ^ u(k, 1)]
    });
    let coded: Vec<u8> = coded.collect();
    // Table 1: the columns start with bits 0, 57, ..., 399, and go down in
    // steps of 64. The first four are the even positions of the four bursts,
    // the last four the odd ones.
    std::array::from_fn(|burst| {
        std::array::from_fn(|j| coded[(57 * (burst + j % 2 * 4) + j / 2 * 64) % 456])
    })
}

/// TS 45.002 §5.2.3.1, with both flags set as in TS 45.003 §4.1.5.
fn normal_burst(coded: &[u8; 114], training: &str) -> [u8; 148] {
    let (first, second) = coded.split_at(57);
    let training: Vec<u8> = training.bytes().map(|b| b - b'0').collect();
    let burst = [&[0; 3], first, &[1], &training, &[1], second, &[0; 3]].concat();
    burst.try_into().unwrap()
}

/// A burst ready for modulation.
struct Burst {
    /// Modulating values from bit -PADDING on; ones surround the burst
    /// (TS 45.004 §2.2, §2.3).
    alpha: Vec<f64>,
    /// Sum of the values before each index.
    sum: Vec<f64>,
    phase: f64,
}

const PADDING: usize = 170;

impl Burst {
    fn new(bits: [u8; 148], phase: f64) -> Self {
        let mut stream = vec![1; PADDING];
        stream.extend(bits);
        stream.extend([1; 20]);
        let difference = |i: usize| i.checked_sub(1).map_or(0, |p| stream[i] ^ stream[p]);
        let alpha: Vec<f64> = (0..stream.len())
            .map(|i| 1.0 - 2.0 * f64::from(difference(i)))
            .collect();
        let mut total = 0.0;
        let mut sum = vec![0.0];
        for a in &alpha {
            total += a;
            sum.push(total);
        }
        Self { alpha, sum, phase }
    }

    /// Phase at `time` symbols after the start of bit 0 (TS 45.004 §2.5).
    fn phase(&self, time: f64, pulse: &Pulse) -> f64 {
        let time = time + PADDING as f64;
        let first = (time - Pulse::REACH).ceil() as usize;
        let last = (time + Pulse::REACH).floor() as usize;
        let recent: f64 = (first..=last)
            .map(|i| self.alpha[i] * pulse.at(time - i as f64))
            .sum();
        self.phase + FRAC_PI_2 * (self.sum[first] + recent)
    }
}

/// Integral of g = h * rect (TS 45.004 §2.4), from 0 to 1 around 0.
struct Pulse(Vec<f64>);

impl Pulse {
    const REACH: f64 = 3.0;
    const STEPS: f64 = 512.0;

    fn new() -> Self {
        let delta = 2.0_f64.ln().sqrt() / (TAU * 0.3);
        let count = (2.0 * Self::REACH * Self::STEPS) as usize + 1;
        // Averages a step over a Gaussian and the rectangle, both sampled.
        let gauss = |t: f64| (-t * t / (2.0 * delta * delta)).exp();
        let nodes: Vec<f64> = (-200..=200).map(|i| f64::from(i) / 100.0).collect();
        let weight: f64 = nodes.iter().map(|&t| gauss(t)).sum();
        // Integral of rect: a ramp of one symbol.
        let ramp = |t: f64| (t + 0.5).clamp(0.0, 1.0);
        Self(
            (0..count)
                .map(|i| {
                    let t = i as f64 / Self::STEPS - Self::REACH;
                    let sum: f64 = nodes.iter().map(|&s| gauss(s) * ramp(t - s)).sum();
                    sum / weight
                })
                .collect(),
        )
    }

    fn at(&self, time: f64) -> f64 {
        let x = (time + Self::REACH) * Self::STEPS;
        let i = (x as usize).min(self.0.len() - 2);
        self.0[i] + (self.0[i + 1] - self.0[i]) * (x - i as f64)
    }
}

fn polar(phase: f64) -> Sample {
    let (sin, cos) = phase.sin_cos();
    Sample::new(cos as f32, sin as f32)
}

/// `SplitMix64`.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// In 0 (exclusive) to 1.
    fn uniform(&mut self) -> f64 {
        ((self.next() >> 11) + 1) as f64 / (1_u64 << 53) as f64
    }

    /// Complex Gaussian with variance 1 per component (Box-Muller).
    fn gaussian(&mut self) -> Sample {
        let radius = (-2.0 * self.uniform().ln()).sqrt();
        polar(TAU * self.uniform()) * radius as f32
    }
}
