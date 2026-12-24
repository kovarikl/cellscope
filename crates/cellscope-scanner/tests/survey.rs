//! Surveys of synthetic bands: right channels, right levels, and orderly
//! failure.

#![allow(
    clippy::unwrap_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test code; all signal values are far below the cast limits"
)]

mod support;

use std::time::Duration;

use cellscope_core::{Frequency, FrequencyRange};
use cellscope_gsm::modulation::{MEASURED_SHARE, MEASUREMENT_BANDWIDTH_HZ};
use cellscope_gsm::{Arfcn, Band};
use cellscope_scanner::{
    ChannelLevel, DetectionConfig, Shape, Survey, SurveyConfig, SurveyError, SurveyPlan, Surveyor,
    detect, survey,
};
use cellscope_sdr::synthetic::{Scene, Tone};
use cellscope_sdr::testing::{MockSource, MockStep};
use cellscope_sdr::{IqSource, Sample, SourceError};

use support::{GmskCarrier, GsmBandSource};

const BAND: Band = Band::EGsm900;
const RATE: f64 = 2.4e6;
const DWELL: Duration = Duration::from_millis(40);

fn arfcn(n: u16) -> Arfcn {
    Arfcn::new(n).unwrap()
}

fn downlink(n: u16) -> Frequency {
    BAND.downlink(arfcn(n)).unwrap()
}

fn db(power: f64) -> f64 {
    10.0 * power.log10()
}

fn power(db: f64) -> f64 {
    10.0_f64.powf(db / 10.0)
}

/// White noise that puts `level_dbfs` into the measurement bandwidth.
fn noise_rms(level_dbfs: f64) -> f32 {
    (power(level_dbfs) * RATE / f64::from(MEASUREMENT_BANDWIDTH_HZ)).sqrt() as f32
}

fn scene(tones: Vec<Tone>, noise_dbfs: f64) -> Scene {
    Scene {
        tuning: FrequencyRange::new(
            Frequency::from_mhz(900).unwrap(),
            Frequency::from_mhz(1000).unwrap(),
        )
        .unwrap(),
        tones,
        noise_rms: noise_rms(noise_dbfs),
        seed: 7,
        length: None,
    }
}

fn carriers(list: &[(u16, f64)]) -> Vec<GmskCarrier> {
    list.iter()
        .map(|&(n, level_dbfs)| GmskCarrier {
            frequency: downlink(n),
            power: power(level_dbfs),
            seed: u64::from(n),
        })
        .collect()
}

fn config() -> SurveyConfig {
    SurveyConfig {
        dwell: DWELL,
        ..SurveyConfig::default()
    }
}

fn run(source: &mut dyn IqSource) -> Survey {
    let plan = SurveyPlan::new(BAND, source.capabilities(), config().sample_rate_hz).unwrap();
    survey::survey(source, &plan, &config()).unwrap()
}

/// Candidates as (ARFCN, shape), ascending by ARFCN.
fn found(survey: &Survey) -> Vec<(u16, Shape)> {
    let mut list: Vec<_> = detect::detect(&survey.levels, &DetectionConfig::default())
        .iter()
        .map(|c| (c.channel.arfcn.get(), c.shape))
        .collect();
    list.sort_by_key(|&(n, _)| n);
    list
}

fn level(survey: &Survey, n: u16) -> &ChannelLevel {
    survey
        .levels
        .iter()
        .find(|l| l.channel.arfcn.get() == n)
        .unwrap()
}

/// Five standard errors of a measured power, given the noise and the signal
/// power in the measurement bandwidth B over the dwell time T.
///
/// Averaging noise of power N over BT independent values leaves N/sqrt(BT). A
/// random-data signal S fluctuates by at most the same factor; a tone does
/// not. The signal beats with noise of density N/B: variance 2 S (N/B) / T.
fn tolerance(signal: f64, noise: f64, modulated: bool) -> f64 {
    let bt = f64::from(MEASUREMENT_BANDWIDTH_HZ) * DWELL.as_secs_f64();
    let own = if modulated { signal * signal } else { 0.0 };
    5.0 * ((noise * noise + own + 2.0 * signal * noise) / bt).sqrt()
}

#[test]
fn tones_are_found_with_their_power() {
    // First and last channel of the band, the channel number wrap, both edges
    // of a hop (926.1 MHz: 975 and 984), and a spread of levels.
    let list = [
        (975, -20.0),
        (984, -45.0),
        (1023, -30.0),
        (0, -50.0),
        (62, -58.0),
        (124, -25.0),
    ];
    let tones = list.map(|(n, level_dbfs)| Tone {
        frequency: downlink(n),
        amplitude: power(level_dbfs).sqrt() as f32,
    });
    let mut source = GsmBandSource::new(scene(tones.to_vec(), -70.0), vec![]);
    let survey = run(&mut source);
    assert_eq!(survey.levels.len(), BAND.channel_count());

    let mut expected = list.map(|(n, _)| (n, Shape::Tone));
    expected.sort_by_key(|&(n, _)| n);
    assert_eq!(found(&survey), expected);
    let noise = power(-70.0);
    for (n, level_dbfs) in list {
        let signal = power(level_dbfs);
        let error = level(&survey, n).power - (signal + noise);
        // 1e-4: the f32 amplitude and the Hann leakage outside 120 kHz.
        let limit = tolerance(signal, noise, false) + signal * 1e-4;
        assert!(error.abs() < limit, "ARFCN {n}: {error:e} > {limit:e}");
    }
    // Every other channel holds noise only.
    for l in &survey.levels {
        if !list.iter().any(|&(n, _)| n == l.channel.arfcn.get()) {
            assert!((l.power - noise).abs() < tolerance(0.0, noise, false));
        }
    }
}

#[test]
fn gmsk_carriers_are_found_with_their_power() {
    // 1 and 2 are adjacent and 3 dB apart; 80 is 45 dB above the noise, so its
    // neighbours hold leakage 17 dB above the noise and are no candidates.
    let list = [
        (975, -50.0),
        (1, -40.0),
        (2, -43.0),
        (40, -66.0),
        (80, -25.0),
        (124, -60.0),
    ];
    let noise = power(-70.0);
    let mut source = GsmBandSource::new(scene(vec![], -70.0), carriers(&list));
    let survey = run(&mut source);
    let mut expected = list.map(|(n, _)| (n, Shape::Carrier));
    expected.sort_by_key(|&(n, _)| n);
    assert_eq!(found(&survey), expected);
    for (n, level_dbfs) in list {
        let signal = power(level_dbfs) * MEASURED_SHARE;
        // Leakage between 1 and 2: 27 dB below the stronger one, i.e. at most
        // 0.4 % of the weaker one.
        let limit = tolerance(signal, noise, true) + signal * 0.004;
        let error = level(&survey, n).power - (signal + noise);
        assert!(error.abs() < limit, "ARFCN {n}: {error:e} > {limit:e}");
    }
    // The leakage itself: the numpy result of -27.3 dB, from this generator.
    // Channel 79 is in the same hop as 80.
    let leakage = (level(&survey, 79).power - noise) / level(&survey, 80).power;
    assert!((db(leakage) + 27.3).abs() < 0.5, "{} dB", db(leakage));
}

#[test]
fn detection_follows_the_signal_to_noise_ratio() {
    // The threshold of 2 dB above the floor corresponds to a carrier power in
    // the measurement bandwidth of -2.3 dB relative to the noise. Averaging
    // noise is 5/sqrt(4800) = 7 % or 0.3 dB (five standard errors); the
    // quartile floor lies at most as much lower.
    for (snr_db, detected) in [(-6.0, false), (-4.0, false), (-1.0, true), (3.0, true)] {
        let level_dbfs = -70.0 + snr_db - db(MEASURED_SHARE);
        let mut source = GsmBandSource::new(scene(vec![], -70.0), carriers(&[(30, level_dbfs)]))
            .fixed_at(Frequency::from_hz(941_100_000));
        let list = found(&run(&mut source));
        assert_eq!(!list.is_empty(), detected, "{snr_db} dB: {list:?}");
        if detected {
            assert_eq!(list, [(30, Shape::Carrier)], "{snr_db} dB");
        }
    }
}

#[test]
fn dc_offset_is_not_a_carrier_and_does_not_hide_one() {
    // -30 dBFS, 40 dB above the noise in a channel, on ARFCN 30 (941.0 MHz):
    // a recording may be centred on a channel.
    let dc = Sample::new(0.03, 0.01);
    let source =
        |list: &[(u16, f64)]| GsmBandSource::new(scene(vec![], -70.0), carriers(list)).with_dc(dc);
    let mut empty = source(&[]).fixed_at(downlink(30));
    assert_eq!(found(&run(&mut empty)), []);

    let mut occupied = source(&[(30, -60.0)]).fixed_at(downlink(30));
    let survey = run(&mut occupied);
    assert_eq!(found(&survey), [(30, Shape::Carrier)]);
    // Five of 102 bins are interpolated from neighbours at most a few kHz
    // away. Averaged periodogram bins scatter by 1/sqrt(segments) = 1/9, so
    // even all five wrong by 5 of those are 5 * 0.56 / 102 = 3 %.
    let (signal, noise) = (power(-60.0) * MEASURED_SHARE, power(-70.0));
    let error = level(&survey, 30).power - (signal + noise);
    assert!(error.abs() < tolerance(signal, noise, true) + 0.03 * signal);

    // Freely tuned, the offset falls between channels and disappears.
    assert_eq!(found(&run(&mut source(&[]))), []);
}

#[test]
fn aliases_of_strong_carriers_are_not_candidates() {
    // (carrier, where it appears). As observed on the V4, 948.6 MHz (68) lies
    // 1.5 MHz below the hop at 950.1 MHz and folds onto 951.0 MHz (80). The
    // mirrored case: 935.6 MHz (3) lies 1.5 MHz above the hop at 934.1 MHz and
    // folds onto 933.2 MHz (1015).
    for (carrier, image) in [(68, 80), (3, 1015)] {
        let mut source = GsmBandSource::new(scene(vec![], -70.0), carriers(&[(carrier, -25.0)]))
            .with_aliases(30.0);
        let survey = run(&mut source);
        // It is there: 15 dB above the noise, less 1.1 dB outside 120 kHz,
        // plus the noise itself (0.2 dB). Averaging noise: 0.3 dB.
        let above_noise_db = db(level(&survey, image).power / power(-70.0));
        assert!((above_noise_db - 14.0).abs() < 0.4, "{above_noise_db}");
        // And it is recognised.
        assert_eq!(found(&survey), [(carrier, Shape::Carrier)]);
    }
}

#[test]
fn an_offset_receiver_still_finds_the_right_channel() {
    // +-3.4 kHz is the V4's worst case at 950 MHz (hardware.md).
    for offset_hz in [-3400, 3400] {
        let mut list = carriers(&[(60, -30.0)]);
        list[0].frequency = list[0].frequency.checked_offset(offset_hz).unwrap();
        let mut source = GsmBandSource::new(scene(vec![], -70.0), list)
            .fixed_at(Frequency::from_hz(947_100_000));
        assert_eq!(found(&run(&mut source)), [(60, Shape::Carrier)]);
    }
}

#[test]
fn snapshots_cover_the_usable_band() {
    let mut source = GsmBandSource::new(scene(vec![], -70.0), carriers(&[(30, -40.0)]))
        .fixed_at(Frequency::from_hz(941_100_000));
    let survey = run(&mut source);
    let s = &survey.hops[0].snapshot;
    assert_eq!(s.center.as_hz(), 941_100_000);
    // 2.4 MHz / 2048 bins; +-1.0 MHz is +-853.3 bins.
    assert!((s.step_hz - 1171.875).abs() < 1e-9);
    assert_eq!(s.levels_dbfs.len(), 2 * 853 + 1);
    assert!((s.first_offset_hz + 853.0 * 1171.875).abs() < 1e-6);
    // The strongest level belongs to the carrier 100 kHz below the centre.
    let peak = (0..s.levels_dbfs.len())
        .max_by(|&a, &b| s.levels_dbfs[a].total_cmp(&s.levels_dbfs[b]))
        .unwrap();
    let offset_hz = s.first_offset_hz + peak as f64 * s.step_hz;
    assert!((offset_hz + 100_000.0).abs() < 80_000.0, "{offset_hz}");
}

/// Surveys the first hop of the mock's fixed frequency. One stall of the mock
/// lasts for the longest read, 250 ms, or longer on a busy machine.
fn measure_mock(
    script: Vec<MockStep>,
    stall_timeout: Duration,
) -> (MockSource, Result<(u64, u32), SurveyError>) {
    let mut source = MockSource::new(Frequency::from_hz(935_500_000), script);
    let config = SurveyConfig {
        sample_rate_hz: MockSource::SAMPLE_RATE_HZ,
        dwell: Duration::from_millis(10),
        stall_timeout,
        ..SurveyConfig::default()
    };
    let plan = SurveyPlan::new(BAND, source.capabilities(), config.sample_rate_hz).unwrap();
    let result = Surveyor::new(config)
        .unwrap()
        .measure(&mut source, &plan.hops[0]);
    (source, result.map(|m| (m.samples, m.discontinuities)))
}

#[test]
fn losses_and_short_stalls_are_tolerated() {
    use MockStep::{Lose, LoseUnknown, Samples, Stall};
    // Far above one stall, so that a late wake-up does not look like a failure.
    let patient = Duration::from_secs(30);
    let (_, result) = measure_mock(
        vec![
            Samples(3000),
            Lose(500),
            Samples(3000),
            Stall,
            LoseUnknown,
            Samples(100_000),
        ],
        patient,
    );
    assert_eq!(result.unwrap(), (10_000, 2));
    // A finite source may deliver less than the dwell time.
    let (_, result) = measure_mock(vec![Samples(5000)], patient);
    assert_eq!(result.unwrap(), (5000, 0));
}

#[test]
fn failures_are_reported_and_stop_the_source() {
    use MockStep::{Disconnect, Lose, Samples, Stall};
    // A stall lasts one read, 100 ms or longer. Four exceed this in any case.
    let impatient = Duration::from_millis(300);
    let silence = [Samples(3000), Stall, Stall, Stall, Stall].to_vec();
    // Stopped: configuring again is allowed only then.
    let restartable = |source: &mut MockSource| {
        let config = cellscope_sdr::StreamConfig::new(
            Frequency::from_hz(935_500_000),
            MockSource::SAMPLE_RATE_HZ,
        );
        source.configure(&config).is_ok()
    };
    let (mut source, result) = measure_mock(silence, impatient);
    assert!(matches!(result, Err(SurveyError::Stalled)), "{result:?}");
    assert!(restartable(&mut source));

    // Enough samples, but no 2048 in a row.
    let (mut source, result) = measure_mock(vec![Samples(2000), Lose(1), Samples(2000)], impatient);
    assert!(
        matches!(result, Err(SurveyError::TooShort(_))),
        "{result:?}"
    );
    assert!(restartable(&mut source));

    let (_, result) = measure_mock(vec![Samples(3000), Disconnect], impatient);
    assert!(matches!(
        result,
        Err(SurveyError::Source(SourceError::DeviceLost(_)))
    ));
}

#[test]
fn unusable_transform_sizes_are_rejected() {
    for fft_size in [0, 1, 128] {
        let config = SurveyConfig {
            fft_size,
            ..SurveyConfig::default()
        };
        assert!(Surveyor::new(config).is_err(), "{fft_size}");
    }
}
