//! Reception of synthetic BCCH blocks under impairments.

#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::print_stdout,
    reason = "test code; casts of small counts and of deliberate f32 samples"
)]

mod support;

use cellscope_dsp::Sample;
use cellscope_gsm::bcch::{Block, receive};
use cellscope_gsm::phy::ChannelSelector;
use cellscope_gsm::rr::sch::Bsic;
use cellscope_gsm::sync::{Synchronization, cells, synchronise};
use support::Scene;

/// Symbols that hold frames 0 to 5 of a multiframe, with delays up to 200.
const ONE_BLOCK: f64 = 1250.0 * 5.0 + 156.25 + 250.0;

fn baseband(scene: &Scene, symbols: f64) -> Vec<Sample> {
    baseband_at(scene, symbols, scene.sample_rate_hz)
}

/// For a receiver that believes the sample rate to be `nominal_hz`.
fn baseband_at(scene: &Scene, symbols: f64, nominal_hz: f64) -> Vec<Sample> {
    let mut selector = ChannelSelector::new(scene.carrier_hz, nominal_hz).unwrap();
    let mut output = Vec::new();
    selector.process(&scene.render(symbols), &mut output);
    output
}

/// All blocks of the first cell found, and its synchronisation bursts.
fn blocks(scene: &Scene, symbols: f64) -> (Vec<Synchronization>, Vec<Block>) {
    let x = baseband(scene, symbols);
    let cell = cells(&synchronise(&x)).into_iter().next();
    let cell = cell.unwrap_or_default();
    let blocks = receive(&x, &cell);
    (cell, blocks)
}

/// The scene starts at frame 0 of 51 and holds one block, which is right.
fn assert_received(scene: &Scene) {
    let (_, blocks) = blocks(scene, ONE_BLOCK);
    assert_eq!(blocks.len(), 1, "{scene:?}");
    assert_eq!(blocks[0].frame_number.get(), scene.first_frame + 2);
    let expected = scene.payload(scene.first_frame);
    assert_eq!(blocks[0].octets, Ok(expected), "{scene:?}");
}

/// `measure_success_rates` decodes 400 of 400 blocks here.
const ES_N0_DB: f64 = 8.0;

#[test]
fn blocks_are_decoded_with_every_training_sequence() {
    for bcc in 0..8 {
        assert_received(&Scene {
            bsic: 8 * (7 - bcc) + bcc,
            es_n0_db: ES_N0_DB,
            seed: u64::from(bcc),
            ..Scene::default()
        });
    }
}

/// The receiver would still decode with a wrong bit in its copy of a training
/// sequence. The generator has its own copy.
#[test]
fn every_training_sequence_fits_completely() {
    for bsic in 0..8 {
        let scene = Scene {
            bsic,
            es_n0_db: 40.0,
            ..Scene::default()
        };
        let (_, blocks) = blocks(&scene, ONE_BLOCK);
        // Noise and the part of GMSK that is not linear in the bits leave
        // about 1 %. One wrong bit of 26 would leave more than 1/26.
        assert!(blocks[0].fit > 0.97, "{bsic}: {}", blocks[0].fit);
    }
}

#[test]
fn blocks_are_decoded_at_any_frequency_and_timing_offset() {
    let offsets = [-15.0, -7.5, -3.4, -0.5, 0.0, 0.5, 3.4, 7.5, 15.0];
    // Steps of 1/8 symbol cover all phases of the four samples per symbol.
    for (eighths, khz) in (0_u8..).zip(offsets) {
        assert_received(&Scene {
            error_hz: khz * 1e3,
            delay_symbols: 60.0 + f64::from(eighths) / 8.0,
            es_n0_db: ES_N0_DB,
            seed: u64::from(eighths),
            ..Scene::default()
        });
    }
}

#[test]
fn echoes_are_equalised() {
    // As strong as the first path, up to two symbols (7.4 us) later.
    for (seed, delay) in (0..).zip([0.5, 1.0, 1.5, 2.0]) {
        assert_received(&Scene {
            echo: Some((delay, Sample::new(0.0, 1.0))),
            es_n0_db: 15.0,
            seed,
            ..Scene::default()
        });
    }
}

/// Every complete block in a long buffer, at the right frame numbers and only
/// there, across the end of the hyperframe.
#[test]
fn blocks_are_found_at_their_places_in_the_multiframe() {
    // From frame 45 of 51: blocks 8, 59 and 110 frames later. The buffer ends
    // in the last one.
    let scene = Scene {
        first_frame: 2_715_648 - 6 - 51,
        error_hz: 700.0,
        ..Scene::default()
    };
    let (cell, blocks) = blocks(&scene, 1250.0 * 112.0);
    assert!(cell.len() > 1);
    let frames: Vec<u32> = blocks.iter().map(|b| b.frame_number.get()).collect();
    assert_eq!(frames, [2_715_648 - 49, 2]);
    for block in &blocks {
        let expected = scene.payload(block.frame_number.get());
        assert_eq!(block.octets, Ok(expected));
    }
}

/// A synchronisation burst after the block, or far from it, is enough.
#[test]
fn any_synchronisation_burst_of_the_cell_will_do() {
    let scene = Scene::default();
    let x = baseband(&scene, 1250.0 * 58.0);
    let cell = cells(&synchronise(&x)).remove(0);
    assert_eq!(cell.len(), 6);
    let all = receive(&x, &cell);
    assert_eq!(all.len(), 2);
    for one in &cell {
        let found = receive(&x, std::slice::from_ref(one));
        assert_eq!(found.len(), 2);
        for (a, b) in found.iter().zip(&all) {
            assert_eq!((a.frame_number, a.octets), (b.frame_number, b.octets));
            assert!(a.octets.is_ok());
        }
    }
    assert_eq!(receive(&x, &[]), []);
}

/// The clock of a receiver sets its frequency and its sample rate. The
/// largest frequency offset, 15 kHz, is 16 ppm at 940 MHz.
fn check_clock_error(ppm: f64) {
    let scene = Scene {
        // Low, to keep the test short.
        sample_rate_hz: 1.4e6 * (1.0 + ppm * 1e-6),
        error_hz: -ppm * 940.0,
        es_n0_db: ES_N0_DB,
        ..Scene::default()
    };
    let x = baseband_at(&scene, 1250.0 * (51.0 * 3.0 + 7.0), 1.4e6);
    let cell = cells(&synchronise(&x)).remove(0);
    let decoded = |bursts| {
        let octets = receive(&x, bursts).into_iter().map(|b| b.octets.is_ok());
        octets.collect::<Vec<_>>()
    };
    // Three symbols of drift from the first block to the last.
    assert_eq!(decoded(&cell), [true; 4], "{ppm} ppm");
    // One burst reaches the next multiframe, one symbol of drift away.
    assert_eq!(decoded(&cell[..1])[..2], [true; 2], "{ppm} ppm");
}

#[test]
fn a_fast_clock_is_followed() {
    check_clock_error(16.0);
}

#[test]
fn a_slow_clock_is_followed() {
    check_clock_error(-16.0);
}

#[test]
fn truncated_captures_are_harmless() {
    let scene = Scene::default();
    let x = baseband(&scene, ONE_BLOCK);
    let cell = cells(&synchronise(&x)).remove(0);
    // Delay, four frames to the last burst's frame, 148 bits.
    let end = ((60.0 + 5.0 * 1250.0 + 148.0) * 4.0) as usize;
    for len in (0..x.len()).step_by(97) {
        let found = receive(&x[..len], &cell);
        if len < end {
            assert_eq!(found, [], "{len} samples");
        } else if len > end + 10 * 4 {
            assert_eq!(found.len(), 1, "{len} samples");
        }
    }
    // The block starts before the buffer.
    let cut = ((60.0 + 2.0 * 1250.0) * 4.0) as usize + 40;
    let mut later = cell;
    later[0].start -= cut as f64;
    assert_eq!(receive(&x[cut..], &later), []);
}

/// Three of four bursts hold enough of the code.
#[test]
fn a_silent_burst_is_bridged() {
    let scene = Scene::default();
    for frame in 2..6 {
        let mut x = baseband(&scene, ONE_BLOCK);
        let cell = cells(&synchronise(&x)).remove(0);
        let start = (60.0 * 4.0 + 5000.0 * f64::from(frame)) as usize - 40;
        x[start..start + 700].fill(Sample::default());
        let found = receive(&x, &cell);
        assert_eq!(found[0].octets, Ok(scene.payload(scene.first_frame)));
    }
}

#[test]
fn impossible_positions_are_harmless() {
    let scene = Scene::default();
    let x = baseband(&scene, ONE_BLOCK);
    let mut cell = cells(&synchronise(&x)).remove(0);
    for start in [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e300, -1e14, 1e14] {
        cell[0].start = start;
        assert_eq!(receive(&x, &cell), []);
    }
}

/// A block that is not there is reported as failed, never with octets.
#[test]
fn other_signals_give_no_octets() {
    let scene = Scene::default();
    let mut x = baseband(&scene, ONE_BLOCK);
    let cell = cells(&synchronise(&x)).remove(0);
    // Bursts with the training sequence of another cell.
    for bsic in (0..8).filter(|bcc| *bcc != scene.bsic % 8) {
        let mut other = cell.clone();
        other[0].information.bsic = Bsic::new(bsic).unwrap();
        let found = receive(&x, &other);
        assert_eq!(found.len(), 1);
        assert!(found[0].octets.is_err(), "{bsic}");
    }
    // Frames that are not of the BCCH.
    let mut other = cell.clone();
    other[0].information.frame_number = other[0].information.frame_number.offset(20);
    for block in receive(&x, &other) {
        assert!(block.octets.is_err());
    }
    x[(60.0 * 4.0 + 5000.0 * 1.5) as usize..].fill(Sample::default());
    let silent = receive(&x, &cell);
    assert_eq!(silent.len(), 1);
    assert!(silent[0].octets.is_err());
}

/// Not a check: prints the figures in docs/testing/benchmarks.md.
///
/// ```sh
/// cargo test --release -p cellscope-gsm --test broadcast -- \
///     --ignored --nocapture
/// ```
#[test]
#[ignore = "measurement; takes a minute in release mode"]
fn measure_success_rates() {
    let trials = 400;
    let rate = |scene: Scene| {
        let threads: Vec<_> = (0..4)
            .map(|t| {
                std::thread::spawn(move || {
                    let (mut synchronised, mut decoded) = (0, 0);
                    for i in (t..trials).step_by(4) {
                        let scene = Scene {
                            seed: 1000 + i,
                            delay_symbols: 60.0 + i as f64 * 0.37 % 100.0,
                            bsic: (i % 64) as u8,
                            first_frame: i as u32 * 51 * 133,
                            ..scene
                        };
                        let (cell, blocks) = blocks(&scene, ONE_BLOCK);
                        synchronised += i32::from(!cell.is_empty());
                        for block in blocks {
                            if let Ok(octets) = block.octets {
                                if octets == scene.payload(scene.first_frame) {
                                    decoded += 1;
                                } else {
                                    println!("WRONG {scene:?} {octets:?}");
                                }
                            }
                        }
                    }
                    (synchronised, decoded)
                })
            })
            .collect();
        let sum = threads.into_iter().map(|t| t.join().unwrap());
        let (synchronised, decoded) = sum.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        println!("SCH decoded {synchronised:3}, block decoded {decoded:3} of {trials}");
    };
    for es_n0_db in [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 20.0, 40.0] {
        print!("Es/N0 {es_n0_db:5.1} dB: ");
        rate(Scene {
            es_n0_db,
            ..Scene::default()
        });
    }
    for error_hz in [-15e3, -5e3, 5e3, 15e3] {
        print!("offset {error_hz:7.0} Hz, 8 dB: ");
        rate(Scene {
            error_hz,
            es_n0_db: 8.0,
            ..Scene::default()
        });
    }
    for delay in [0.5, 1.0, 1.5, 2.0, 4.0] {
        print!("equal echo after {delay} symbols, 12 dB: ");
        let echo = Some((delay, Sample::new(0.0, 1.0)));
        rate(Scene {
            echo,
            es_n0_db: 12.0,
            ..Scene::default()
        });
    }
}
