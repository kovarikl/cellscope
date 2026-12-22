//! Throughput of the signal processing blocks. Run with
//! `cargo bench -p cellscope-dsp`; recorded results are in
//! `docs/testing/benchmarks.md`.

#![allow(clippy::unwrap_used, reason = "the parameters are constants")]

use cellscope_dsp::fir::low_pass;
use cellscope_dsp::{FirDecimator, FrequencyShifter, Sample, SpectrumEstimator, Window};
use divan::counter::ItemsCount;
use divan::{Bencher, black_box};

/// 27 ms at 2.4 MS/s.
const SAMPLES: usize = 65_536;

fn main() {
    divan::main();
}

fn signal() -> Vec<Sample> {
    let mut x = vec![Sample::new(0.5, 0.0); SAMPLES];
    if let Ok(mut shifter) = FrequencyShifter::new(0.123, 1.0) {
        shifter.process(&mut x);
    }
    x
}

#[divan::bench(args = [512, 2048, 8192])]
fn spectrum_hann_half_overlap(bencher: Bencher<'_, '_>, size: usize) {
    let x = signal();
    let mut e = SpectrumEstimator::new(size, Window::Hann, size / 2).unwrap();
    bencher
        .counter(ItemsCount::new(SAMPLES))
        .bench_local(|| e.push(black_box(&x)));
}

#[divan::bench]
fn frequency_shift(bencher: Bencher<'_, '_>) {
    let mut x = signal();
    let mut shifter = FrequencyShifter::new(-0.25, 2.4).unwrap();
    bencher
        .counter(ItemsCount::new(SAMPLES))
        .bench_local(|| shifter.process(black_box(&mut x)));
}

#[divan::bench(args = [1, 4, 8])]
fn fir_101_taps(bencher: Bencher<'_, '_>, decimation: usize) {
    let x = signal();
    let mut filter = FirDecimator::new(&low_pass(101, 0.05).unwrap(), decimation).unwrap();
    let mut out = Vec::with_capacity(SAMPLES);
    bencher.counter(ItemsCount::new(SAMPLES)).bench_local(|| {
        out.clear();
        filter.process(black_box(&x), &mut out);
    });
}
