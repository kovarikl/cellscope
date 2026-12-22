//! Reception of synthetic synchronisation bursts under impairments.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::print_stdout,
    reason = "test code; casts of small counts and of deliberate f32 samples"
)]

mod support;

use cellscope_dsp::Sample;
use cellscope_gsm::phy::{BASEBAND_RATE_HZ, ChannelSelector, fcch};
use cellscope_gsm::sync::{Synchronization, same_cell, synchronise};
use support::{SYMBOL_RATE_HZ, Scene};

/// Symbols that hold one FCCH burst and the SCH burst after it, with delays
/// up to 200 symbols.
const ONE_PAIR: f64 = 1250.0 + 156.25 + 350.0;

fn baseband(scene: &Scene, symbols: f64) -> Vec<Sample> {
    let mut selector = ChannelSelector::new(scene.carrier_hz, scene.sample_rate_hz).unwrap();
    let mut output = Vec::new();
    selector.process(&scene.render(symbols), &mut output);
    output
}

/// The result for one burst pair, checked against the scene.
fn receive(scene: &Scene) -> Option<Synchronization> {
    let found = synchronise(&baseband(scene, ONE_PAIR));
    assert!(found.len() <= 1, "{scene:?}: {found:?}");
    let found = *found.first()?;
    assert_eq!(found.information.bsic.get(), scene.bsic, "{scene:?}");
    let frame = found.information.frame_number.get();
    assert_eq!(frame, scene.first_frame + 1, "{scene:?}");
    Some(found)
}

/// Start of the frame after the first, in baseband samples.
fn expected_start(scene: &Scene) -> f64 {
    (scene.delay_symbols + 1250.0) * BASEBAND_RATE_HZ / SYMBOL_RATE_HZ
}

/// At 8 dB, `measure_success_rates` decodes 400 of 400 bursts for offsets up
/// to 15 kHz, with errors of 30 Hz and 0.17 samples rms. The bounds here are
/// six times that.
const ES_N0_DB: f64 = 8.0;
const OFFSET_TOLERANCE_HZ: f64 = 180.0;
const START_TOLERANCE: f64 = 1.0;

fn assert_received(scene: &Scene) {
    let found = receive(scene).unwrap_or_else(|| panic!("nothing in {scene:?}"));
    let offset_error = found.offset_hz - scene.error_hz;
    assert!(offset_error.abs() < OFFSET_TOLERANCE_HZ, "{scene:?}");
    let start_error = found.start - expected_start(scene);
    assert!(start_error.abs() < START_TOLERANCE, "{scene:?}: {found:?}");
}

#[test]
fn bursts_are_decoded_at_any_frequency_offset() {
    for (seed, khz) in (0..).zip([-15.0, -7.5, -3.4, 0.0, 3.4, 7.5, 15.0]) {
        assert_received(&Scene {
            error_hz: khz * 1e3,
            es_n0_db: ES_N0_DB,
            seed,
            ..Scene::default()
        });
    }
}

#[test]
fn bursts_are_decoded_at_any_timing_offset() {
    // Steps of 1/8 symbol cover all phases of the four samples per symbol.
    for eighths in 0..9_u8 {
        assert_received(&Scene {
            delay_symbols: 60.0 + f64::from(eighths) / 8.0,
            es_n0_db: ES_N0_DB,
            bsic: eighths * 7,
            seed: u64::from(eighths),
            ..Scene::default()
        });
    }
}

/// The receiver would still decode with a wrong bit in its training sequence.
/// The generator has its own copy of the sequence.
#[test]
fn the_training_sequence_fits_completely() {
    let found = receive(&Scene {
        es_n0_db: 40.0,
        ..Scene::default()
    });
    // 40 dB leaves 1e-4 of noise, and GMSK is 99 % linear in the bits. One
    // wrong bit of 64 would leave at least 4/64 unexplained.
    let fit = found.unwrap().fit;
    assert!(fit > 0.98, "{fit}");
}

#[test]
fn bursts_are_decoded_at_other_sample_rates() {
    for sample_rate_hz in [1.4e6, 2.56e6, 2_048_000.3] {
        assert_received(&Scene {
            sample_rate_hz,
            es_n0_db: ES_N0_DB,
            carrier_hz: -500e3,
            ..Scene::default()
        });
    }
}

#[test]
fn bursts_are_decoded_near_the_noise() {
    // 400 of 400 in `measure_success_rates` at 4 dB. All SCH positions in the
    // 51-multiframe, and both ends of the frame number range.
    let frames = [
        0,
        51 * 26 + 10,
        51 * 2001 + 20,
        51 * 999 + 30,
        2_715_648 - 11,
    ];
    for (seed, first_frame) in (0..).zip(frames) {
        let scene = Scene {
            es_n0_db: 4.0,
            first_frame,
            bsic: 63 - seed,
            seed: u64::from(seed),
            ..Scene::default()
        };
        assert!(receive(&scene).is_some(), "{scene:?}");
    }
}

#[test]
fn echoes_are_equalised() {
    // As strong as the first path, up to two symbols (7.4 us) later.
    for (seed, delay) in (0..).zip([0.5, 1.0, 1.5, 2.0]) {
        let scene = Scene {
            echo: Some((delay, Sample::new(0.0, 1.0))),
            es_n0_db: 12.0,
            seed,
            ..Scene::default()
        };
        assert!(receive(&scene).is_some(), "{scene:?}");
    }
}

#[test]
fn a_sequence_continues_across_the_end_of_the_hyperframe() {
    // Frames 2 715 637 to 2 715 647, then 0 to 11: FCCH in 40, 0 and 10 of 51.
    let scene = Scene {
        first_frame: 2_715_648 - 11,
        error_hz: 1000.0,
        ..Scene::default()
    };
    let found = synchronise(&baseband(&scene, 1250.0 * 24.0));
    let frames: Vec<u32> = found
        .iter()
        .map(|s| s.information.frame_number.get())
        .collect();
    assert_eq!(frames, [2_715_638, 1, 11]);
    assert!(found.iter().all(|s| same_cell(&found[0], s)));
    // Another identity, frame count or time is another cell.
    let mut other = found[1];
    other.start += 100.0;
    assert!(!same_cell(&found[0], &other));
    other = found[1];
    other.information.frame_number = found[2].information.frame_number;
    assert!(!same_cell(&found[0], &other));
}

#[test]
fn truncated_captures_are_harmless() {
    let scene = Scene::default();
    let x = baseband(&scene, ONE_PAIR);
    let end = expected_start(&scene) + 148.0 * 4.0;
    for len in (0..x.len()).step_by(97) {
        let found = synchronise(&x[..len]);
        // Never without the whole burst; always with the documented margin of
        // 32 symbols for the search and 5 for echoes (and a few for the
        // position from the frequency correction burst).
        if (len as f64) < end {
            assert!(found.is_empty(), "{len} samples");
        } else if len as f64 > end + 42.0 * 4.0 {
            assert_eq!(found.len(), 1, "{len} samples");
        }
    }
}

#[test]
fn other_signals_give_no_result() {
    // Noise only: 60 dB below the noise the carrier does not matter.
    let noise = Scene {
        es_n0_db: -60.0,
        ..Scene::default()
    };
    // Bursts that are neither FCCH nor SCH: frames 2 to 9 of 51.
    let traffic = Scene {
        first_frame: 2,
        ..Scene::default()
    };
    for scene in [noise, traffic] {
        let x = baseband(&scene, 1250.0 * 7.5);
        assert_eq!(fcch::detect(&x), []);
        assert_eq!(synchronise(&x), []);
    }
}

/// Not a check: prints the figures in docs/testing/benchmarks.md.
///
/// ```sh
/// cargo test --release -p cellscope-gsm --test synchronisation -- \
///     --ignored --nocapture
/// ```
#[test]
#[ignore = "measurement; takes 20 s in release mode"]
fn measure_success_rates() {
    let trials = 400;
    let rate = |scene: Scene| {
        let threads: Vec<_> = (0..4)
            .map(|t| {
                std::thread::spawn(move || {
                    let mut detected = 0;
                    let (mut decoded, mut offset, mut start) = (0, 0.0_f64, 0.0_f64);
                    for i in (t..trials).step_by(4) {
                        let scene = Scene {
                            seed: 1000 + i,
                            delay_symbols: 60.0 + i as f64 * 0.37 % 100.0,
                            bsic: (i % 64) as u8,
                            first_frame: i as u32 * 6783 + (i as u32 % 5) * 10,
                            ..scene
                        };
                        let first_frame = scene.first_frame / 51 * 51 + scene.first_frame % 5 * 10;
                        let scene = Scene {
                            first_frame,
                            ..scene
                        };
                        let x = baseband(&scene, ONE_PAIR);
                        detected += u32::from(!fcch::detect(&x).is_empty());
                        for s in synchronise(&x) {
                            if s.information.frame_number.get() != first_frame + 1 {
                                println!("WRONG {scene:?} {s:?}");
                                continue;
                            }
                            decoded += 1;
                            offset += (s.offset_hz - scene.error_hz).powi(2);
                            start += (s.start - expected_start(&scene)).powi(2);
                        }
                    }
                    (detected, decoded, offset, start)
                })
            })
            .collect();
        let sum = threads.into_iter().map(|t| t.join().unwrap());
        let sum = sum.fold((0, 0, 0.0, 0.0), |a, b| {
            (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3)
        });
        let n = f64::from(sum.1).max(1.0);
        println!(
            "FCCH {:5.1} %  SCH {:5.1} %  offset {:5.1} Hz rms  start {:.3} samples rms",
            100.0 * f64::from(sum.0) / trials as f64,
            100.0 * f64::from(sum.1) / trials as f64,
            (sum.2 / n).sqrt(),
            (sum.3 / n).sqrt()
        );
    };
    for es_n0_db in [-2.0, 0.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 20.0, 40.0] {
        print!("Es/N0 {es_n0_db:5.1} dB: ");
        rate(Scene {
            es_n0_db,
            ..Scene::default()
        });
    }
    for error_hz in [-20e3, -15e3, -10e3, -5e3, 5e3, 10e3, 15e3, 20e3] {
        print!("offset {error_hz:7.0} Hz, 8 dB: ");
        rate(Scene {
            error_hz,
            es_n0_db: 8.0,
            ..Scene::default()
        });
    }
    for delay in [0.5, 1.0, 1.5, 2.0, 3.0, 4.0] {
        print!("equal echo after {delay} symbols, 12 dB: ");
        let echo = Some((delay, Sample::new(0.0, 1.0)));
        rate(Scene {
            echo,
            es_n0_db: 12.0,
            ..Scene::default()
        });
    }
}
