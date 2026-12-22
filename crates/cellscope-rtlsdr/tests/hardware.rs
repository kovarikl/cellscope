//! Tests on a real RTL-SDR Blog V4. Opt-in, never run in CI:
//!
//! ```sh
//! CELLSCOPE_HW_TESTS=1 cargo test --release -p cellscope-rtlsdr \
//!     --features hardware-tests -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! Options: `CELLSCOPE_HW_RATE` (Hz, default 2400000), `CELLSCOPE_HW_SECONDS`
//! (length of the recording test, default 60) and `CELLSCOPE_HW_UNPLUG=1`
//! (runs the test that asks for the receiver to be unplugged).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stdout,
    reason = "test helpers fail the test; measurements are printed for the record"
)]

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use cellscope_core::{Frequency, FrequencyRange};
use cellscope_rtlsdr::{RtlSdrSource, devices};
use cellscope_sdr::sample::to_cu8;
use cellscope_sdr::sigmf::{Description, SigMfSource, SigMfWriter};
use cellscope_sdr::testing::conformance::{Profile, check};
use cellscope_sdr::{
    Gain, GainSetting, IqSource, ReadInfo, Sample, SampleFormat, SourceError, StreamConfig,
};

const TIMEOUT: Duration = Duration::from_millis(500);

fn env_number(name: &str, default: u32) -> u32 {
    std::env::var(name).map_or(default, |v| v.parse().unwrap())
}

fn rate() -> u32 {
    env_number("CELLSCOPE_HW_RATE", 2_400_000)
}

fn mhz(v: u64) -> Frequency {
    Frequency::from_mhz(v).unwrap()
}

/// Opens the first receiver. A missing opt-in fails rather than passes, so
/// that a skipped run cannot be mistaken for a result.
fn open() -> RtlSdrSource {
    assert!(
        std::env::var("CELLSCOPE_HW_TESTS").is_ok_and(|v| v == "1"),
        "set CELLSCOPE_HW_TESTS=1 to use the attached receiver"
    );
    RtlSdrSource::open(0).unwrap()
}

/// Verifies the test pattern: byte k of the stream is `offset + k` modulo
/// 256. The offset is unknown at first, then fixed. Lost samples that are
/// accounted for in `first_sample` keep it, any other loss changes it.
#[derive(Default)]
struct Pattern {
    offset: Option<u8>,
    /// Sample index and jump (in bytes, modulo 256) of each break.
    breaks: Vec<(u64, u8)>,
}

impl Pattern {
    fn check(&mut self, info: &ReadInfo, buf: &[Sample]) {
        let first_byte = u8::try_from(info.first_sample * 2 % 256).unwrap();
        let bytes = buf[..info.samples].iter().flat_map(|s| to_cu8(*s));
        let mut index = first_byte;
        for (n, byte) in (0..).zip(bytes) {
            let offset = byte.wrapping_sub(index);
            if let Some(expected) = self.offset.filter(|expected| *expected != offset) {
                let jump = offset.wrapping_sub(expected);
                self.breaks.push((info.first_sample + n / 2, jump));
            }
            self.offset = Some(offset);
            index = index.wrapping_add(1);
        }
    }
}

#[test]
#[ignore = "needs an RTL-SDR"]
fn blog_v4_is_enumerated_with_its_capabilities() {
    let devices = devices().unwrap();
    println!("devices: {devices:?}");
    assert!(
        devices
            .iter()
            .any(|d| d.manufacturer == "RTLSDRBlog" && d.product == "Blog V4")
    );
    let source = open();
    let caps = source.capabilities();
    println!("capabilities: {caps:?}");
    let gsm_900 = FrequencyRange::new(mhz(925), mhz(960)).unwrap();
    assert!(caps.tuning.covers(&gsm_900));
    assert!(caps.gain.automatic() && caps.gain.steps().len() > 1);
    assert_eq!(caps.native_format, SampleFormat::Cu8);
}

#[test]
#[ignore = "needs an RTL-SDR"]
fn source_conforms() {
    let mut source = open();
    let profile = Profile {
        config: StreamConfig::new(mhz(947), rate()),
        length: None,
        repeatable: false,
        read_timeout: TIMEOUT,
        stop_limit: Duration::from_millis(500),
    };
    check(&mut source, &profile).unwrap();
}

/// Records the test pattern, which proves for every byte that nothing was
/// lost between the ADC interface and the file.
#[test]
#[ignore = "needs an RTL-SDR"]
fn long_recording_loses_nothing() {
    let seconds = env_number("CELLSCOPE_HW_SECONDS", 60);
    let mut source = open();
    source.set_test_mode(true).unwrap();
    let applied = source
        .configure(&StreamConfig::new(mhz(947), rate()))
        .unwrap();
    let rate_hz = applied.sample_rate_hz;

    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hw-test-pattern");
    for suffix in ["sigmf-meta", "sigmf-data"] {
        let _ = fs::remove_file(path.with_extension(suffix));
    }
    let mut writer = SigMfWriter::create(
        &path,
        SampleFormat::Cu8,
        applied,
        SystemTime::now(),
        Description::default(),
    )
    .unwrap();

    let mut buf = vec![Sample::default(); 65_536];
    let mut pattern = Pattern::default();
    let (mut received, mut lost, mut gaps) = (0_u64, 0, 0);
    let wanted = u64::from(seconds) * u64::from(rate());
    source.start().unwrap();
    let begin = Instant::now();
    while received < wanted {
        let info = source.read(&mut buf, TIMEOUT).unwrap();
        if let Some(gap) = info.discontinuity {
            gaps += 1;
            lost += gap.lost_samples.unwrap();
        }
        received += info.samples as u64;
        pattern.check(&info, &buf);
        writer.write(&info, &buf).unwrap();
    }
    let elapsed = begin.elapsed().as_secs_f64();
    source.stop().unwrap();
    source.set_test_mode(false).unwrap();
    writer.finish().unwrap();

    #[allow(clippy::cast_precision_loss)]
    let measured = received as f64 / elapsed;
    println!(
        "{rate_hz:.3} S/s nominal: {received} samples in {elapsed:.2} s ({measured:.0} S/s by \
         the host clock), {gaps} gaps, {lost} samples dropped by the queue, breaks in the test \
         pattern (sample, jump): {:?}",
        pattern.breaks
    );
    let recording = SigMfSource::open(&path).unwrap();
    assert!(recording.verify_checksum().unwrap());
    assert_eq!(recording.metadata().captures.len(), 1);
    assert_eq!((gaps, lost, pattern.breaks.len()), (0, 0, 0));
    for suffix in ["sigmf-meta", "sigmf-data"] {
        fs::remove_file(path.with_extension(suffix)).unwrap();
    }
}

/// The receiver keeps old samples across a restart. None of them may appear
/// in the new stream.
#[test]
#[ignore = "needs an RTL-SDR"]
fn restarted_streams_contain_no_stale_samples() {
    let mut source = open();
    source.set_test_mode(true).unwrap();
    let mut buf = vec![Sample::default(); 4096];
    for start in 0..24 {
        let rate = [250_000, 1_000_000, 2_400_000][start % 3];
        source
            .configure(&StreamConfig::new(mhz(947), rate))
            .unwrap();
        source.start().unwrap();
        let mut pattern = Pattern::default();
        for _ in 0..16 {
            let info = source.read(&mut buf, TIMEOUT).unwrap();
            pattern.check(&info, &buf);
        }
        source.stop().unwrap();
        assert_eq!(pattern.breaks, [], "start {start} at {rate} Hz");
    }
    source.set_test_mode(false).unwrap();
}

/// A reader that pauses for longer than the queue lasts must see a gap of
/// exactly the right size. The test pattern tells (modulo 128 samples).
#[test]
#[ignore = "needs an RTL-SDR"]
fn overruns_are_reported_with_their_size() {
    let mut source = open();
    source.set_test_mode(true).unwrap();
    source
        .configure(&StreamConfig::new(mhz(947), 2_400_000))
        .unwrap();
    source.start().unwrap();
    let mut buf = vec![Sample::default(); 16_384];
    let mut pattern = Pattern::default();
    let mut gaps = Vec::new();
    for read in 0..400 {
        if read == 50 {
            std::thread::sleep(Duration::from_millis(1500));
        }
        let info = source.read(&mut buf, TIMEOUT).unwrap();
        gaps.extend(info.discontinuity.map(|gap| gap.lost_samples.unwrap()));
        pattern.check(&info, &buf);
    }
    source.stop().unwrap();
    source.set_test_mode(false).unwrap();
    println!("gaps after a pause of 1.5 s: {gaps:?} samples");
    assert!(!gaps.is_empty());
    assert_eq!(pattern.breaks, []);
}

/// Mean power relative to full scale, in dB, after the settling transient.
fn level_db(source: &mut RtlSdrSource, config: &StreamConfig) -> f64 {
    source.configure(config).unwrap();
    source.start().unwrap();
    let mut buf = vec![Sample::default(); 240_000];
    let (mut power, mut count) = (0.0, 0.0);
    for read in 0..4 {
        let info = source.read(&mut buf, TIMEOUT).unwrap();
        if read > 0 {
            for s in &buf[..info.samples] {
                power += f64::from(s.norm_sqr());
                count += 1.0;
            }
        }
    }
    source.stop().unwrap();
    10.0 * (power / count).log10()
}

#[test]
#[ignore = "needs an RTL-SDR"]
fn gain_setting_takes_effect() {
    let mut source = open();
    let gains = source.capabilities().gain.clone();
    let mut config = StreamConfig::new(mhz(947), 2_400_000);
    let mut level = |gain: Gain| {
        config.gain = Some(GainSetting::Manual(gain));
        let level = level_db(&mut source, &config);
        println!("{gain}: {level:.1} dBFS");
        level
    };
    let steps = gains.steps();
    let (min, max) = (steps[0], steps[steps.len() - 1]);
    level(steps[steps.len() / 2]);
    // How far the levels differ depends on what the antenna receives, because
    // at minimum gain only converter noise is left. So the test is relative:
    // alternating, to rule out drift, the lowest level at maximum gain must
    // be twice the power (3 dB) of the highest level at minimum gain. The
    // estimates themselves fluctuate by about 0.01 dB (720 000 samples).
    let pairs = [(); 4].map(|()| (level(min), level(max)));
    let highest_low = pairs.iter().map(|p| p.0).fold(f64::MIN, f64::max);
    let lowest_high = pairs.iter().map(|p| p.1).fold(f64::MAX, f64::min);
    assert!(lowest_high > highest_low + 3.0);
}

/// Prints how long a retune takes. Not a pass criterion: the number informs
/// the scan planning of M2.
#[test]
#[ignore = "needs an RTL-SDR"]
fn retuning_works_and_is_timed() {
    let mut source = open();
    let mut buf = vec![Sample::default(); 1024];
    let mut times = Vec::new();
    for hop in 0..20 {
        let center = mhz(926 + hop % 34);
        let begin = Instant::now();
        source.stop().unwrap();
        let applied = source
            .configure(&StreamConfig::new(center, 2_400_000))
            .unwrap();
        source.start().unwrap();
        let info = source.read(&mut buf, TIMEOUT).unwrap();
        times.push(begin.elapsed());
        assert_eq!((applied.center_frequency, info.first_sample), (center, 0));
    }
    times.sort();
    println!(
        "stop + configure + start + first samples: min {:?}, median {:?}, max {:?}",
        times[0], times[10], times[19]
    );
}

#[test]
#[ignore = "needs an RTL-SDR"]
fn a_second_open_is_refused_and_dropping_releases_the_device() {
    let source = open();
    let second = RtlSdrSource::open(0).map(drop);
    println!("second open: {second:?}");
    assert!(matches!(second, Err(SourceError::Unavailable(_))));
    drop(source);
    drop(open());
}

#[test]
#[ignore = "needs an RTL-SDR and a person to unplug it"]
fn unplugging_reports_a_lost_device() {
    if std::env::var("CELLSCOPE_HW_UNPLUG").is_err() {
        println!("NOT TESTED: set CELLSCOPE_HW_UNPLUG=1 and be ready to unplug the receiver");
        return;
    }
    let mut source = open();
    source
        .configure(&StreamConfig::new(mhz(947), 2_400_000))
        .unwrap();
    source.start().unwrap();
    println!(">>> unplug the receiver now (30 s)");
    let mut buf = vec![Sample::default(); 65_536];
    let begin = Instant::now();
    let error = loop {
        assert!(begin.elapsed() < Duration::from_secs(30), "not unplugged");
        match source.read(&mut buf, TIMEOUT) {
            Ok(_) | Err(SourceError::Timeout) => {}
            Err(e) => break e,
        }
    };
    println!("read: {error}");
    assert!(matches!(error, SourceError::DeviceLost(_)));
    assert!(matches!(source.start(), Err(SourceError::DeviceLost(_))));
    source.stop().unwrap();
}
