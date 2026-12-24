//! `SigMF` files: written by an independent tool, by ourselves, and broken.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure should abort the test"
)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use cellscope_core::Frequency;
use cellscope_sdr::sigmf::{
    self, Description, RecordError, Recordings, SigMfError, SigMfSource, SigMfWriter,
};
use cellscope_sdr::testing::{MockSource, MockStep};
use cellscope_sdr::{
    AppliedConfig, ConfigError, Gain, GainSetting, IqSource, ReadInfo, Sample, SampleFormat,
    SourceError, StreamConfig,
};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/");

/// An empty directory for one test.
fn scratch(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Plays a stream in reads of up to `size` samples.
fn play(
    source: &mut dyn IqSource,
    config: &StreamConfig,
    size: usize,
) -> Vec<(ReadInfo, Vec<Sample>)> {
    source.configure(config).unwrap();
    source.start().unwrap();
    let mut buf = vec![Sample::default(); size];
    let mut reads = Vec::new();
    loop {
        match source.read(&mut buf, Duration::from_secs(1)) {
            Ok(info) => reads.push((info, buf[..info.samples].to_vec())),
            Err(SourceError::EndOfStream) => break,
            Err(e) => panic!("{e}"),
        }
    }
    source.stop().unwrap();
    reads
}

/// (first sample, sample count, loss) of each read.
fn layout(reads: &[(ReadInfo, Vec<Sample>)]) -> Vec<(u64, usize, Option<Option<u64>>)> {
    reads
        .iter()
        .map(|(i, _)| {
            (
                i.first_sample,
                i.samples,
                i.discontinuity.map(|d| d.lost_samples),
            )
        })
        .collect()
}

/// Vector set SIGMF-PY-1 (docs/testing/validation.md).
#[test]
fn reads_cu8_written_by_sigmf_python() {
    let mut source = SigMfSource::open(format!("{FIXTURES}golden/sigmf-python-cu8")).unwrap();
    assert!(source.verify_checksum().unwrap());
    assert_eq!(source.capabilities().native_format, SampleFormat::Cu8);
    let recorder = source.metadata().global.recorder.as_deref();
    assert_eq!(recorder, Some("sigmf-python 1.16.1"));

    // The generator's formula for the interleaved bytes of the file.
    let byte = |k: usize| f32::from(u8::try_from((7 * k + 3) % 256).unwrap());
    let expected = |sample: usize| {
        let component = |k| (byte(k) - 127.5) / 127.5;
        Sample::new(component(2 * sample), component(2 * sample + 1))
    };

    let first = source.default_config();
    assert_eq!(
        first,
        StreamConfig::new(Frequency::from_hz(947_200_000), 2_400_000)
    );
    let reads = play(&mut source, &first, 1000);
    assert_eq!(
        layout(&reads),
        [(0, 400, None), (500, 300, Some(Some(100)))]
    );
    let samples = reads.iter().flat_map(|(_, s)| s);
    for (n, sample) in samples.enumerate() {
        assert_eq!(*sample, expected(n), "sample {n}");
    }

    // The part recorded at the other centre frequency is a stream of its own.
    let second = StreamConfig::new(Frequency::from_hz(935_200_000), 2_400_000);
    let reads = play(&mut source, &second, 1000);
    assert_eq!(layout(&reads), [(0, 300, None)]);
    assert_eq!(reads[0].1[0], expected(700));

    let elsewhere = StreamConfig::new(Frequency::from_hz(940_000_000), 2_400_000);
    assert!(matches!(
        source.configure(&elsewhere),
        Err(SourceError::Config(_))
    ));
}

#[test]
fn reads_cf32_written_by_sigmf_python() {
    let mut source = SigMfSource::open(format!("{FIXTURES}golden/sigmf-python-cf32")).unwrap();
    assert!(source.verify_checksum().unwrap());
    let config = source.default_config();
    assert_eq!(config, StreamConfig::new(Frequency::from_hz(0), 1_083_333));
    let applied = source.configure(&config).unwrap();
    // The exact rate survives, although it is selected by its nearest integer.
    assert!((applied.sample_rate_hz - 1_083_333.333_333_333_3).abs() < 1e-9);

    let reads = play(&mut source, &config, 100);
    assert_eq!(
        layout(&reads),
        [(0, 100, None), (100, 100, None), (200, 56, None)]
    );
    for (n, sample) in (0_u16..).zip(reads.iter().flat_map(|(_, s)| s)) {
        let n = f32::from(n);
        assert_eq!(*sample, Sample::new(n / 256.0, -n / 512.0));
    }
}

#[test]
fn reads_the_committed_tone() {
    let mut source = SigMfSource::open(format!("{FIXTURES}synthetic/ci-tone")).unwrap();
    assert!(source.verify_checksum().unwrap());
    let config = source.default_config();
    let reads = play(&mut source, &config, 4096);
    assert_eq!(layout(&reads), [(0, 4096, None)]);
    // Vector set SDR-TONE-1: each sample is the previous one times j.
    for pair in reads[0].1.windows(2) {
        assert_eq!(pair[1], Sample::new(-pair[0].im, pair[0].re));
    }
}

fn applied() -> AppliedConfig {
    AppliedConfig {
        center_frequency: Frequency::from_mhz(947).unwrap(),
        sample_rate_hz: 1_000_000.0,
        gain: Some(GainSetting::Manual(Gain::from_tenths_db(297))),
        correction_ppm: -2,
    }
}

/// Records everything a mock with `script` delivers.
fn record(path: PathBuf, format: SampleFormat, script: Vec<MockStep>) -> SigMfSource {
    let center = applied().center_frequency;
    let mut mock = MockSource::new(center, script);
    let config = StreamConfig::new(center, MockSource::SAMPLE_RATE_HZ);
    let description = Description {
        hw: Some("mock".to_owned()),
        provenance: Some("unit test".to_owned()),
        expected: Some(serde_json::json!([{ "arfcn": 60, "source": "invented" }])),
        ..Description::default()
    };
    // 2026-12-23T10:00:00Z, see TIME-UTC-1.
    let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_020_000);
    let mut writer = SigMfWriter::create(&path, format, applied(), start, description).unwrap();
    for (info, samples) in play(&mut mock, &config, 64) {
        writer.write(&info, &samples).unwrap();
    }
    let written = writer.finish().unwrap();
    let source = SigMfSource::open(&path).unwrap();
    assert_eq!(source.metadata(), &written);
    assert!(source.verify_checksum().unwrap());
    source
}

#[test]
fn recordings_keep_samples_losses_and_settings() {
    use MockStep::{Lose, LoseUnknown, Samples};
    let script = vec![
        Lose(8),
        Samples(100),
        Lose(50),
        Samples(30),
        LoseUnknown,
        Samples(5),
    ];
    let path = scratch("keep").join("rec");
    let mut source = record(path, SampleFormat::Cf32Le, script);

    let captures = &source.metadata().captures;
    let index: Vec<_> = captures
        .iter()
        .map(|c| (c.sample_start, c.global_index))
        .collect();
    // After an unknown loss the position is unknown and must not be invented.
    assert_eq!(index, [(0, Some(8)), (100, Some(158)), (130, None)]);
    let times: Vec<_> = captures.iter().map(|c| c.datetime.as_deref()).collect();
    assert_eq!(
        times,
        [
            Some("2026-12-23T10:00:00.000008Z"),
            Some("2026-12-23T10:00:00.000158Z"),
            None
        ]
    );
    let global = &source.metadata().global;
    assert_eq!(global.hw.as_deref(), Some("mock"));
    assert_eq!(global.provenance.as_deref(), Some("unit test"));
    assert_eq!(global.expected.as_ref().unwrap()[0]["arfcn"], 60);

    let config = source.default_config();
    assert_eq!(source.configure(&config).unwrap(), applied());
    let reads = play(&mut source, &config, 1000);
    // Playback counts from the first stored sample.
    assert_eq!(
        layout(&reads),
        [
            (0, 100, None),
            (150, 30, Some(Some(50))),
            (180, 5, Some(None))
        ]
    );
    assert_eq!(reads[0].1[99], MockSource::sample_at(107));
    assert_eq!(reads[1].1[0], MockSource::sample_at(158));
}

#[test]
fn recording_cu8_reproduces_the_original_bytes() {
    let original = SigMfSource::open(format!("{FIXTURES}golden/sigmf-python-cu8")).unwrap();
    let config = original.default_config();
    let mut source = original;
    let copy = scratch("lossless").join("copy");
    let mut writer = SigMfWriter::create(
        &copy,
        SampleFormat::Cu8,
        source.configure(&config).unwrap(),
        SystemTime::now(),
        Description::default(),
    )
    .unwrap();
    for (info, samples) in play(&mut source, &config, 77) {
        writer.write(&info, &samples).unwrap();
    }
    writer.finish().unwrap();
    let read = |base: String| fs::read(base + ".sigmf-data").unwrap();
    let copied = read(copy.to_str().unwrap().to_owned());
    assert_eq!(
        copied,
        read(format!("{FIXTURES}golden/sigmf-python-cu8"))[..1400]
    );
}

#[test]
fn existing_recordings_are_never_overwritten() {
    let dir = scratch("overwrite");
    for existing in ["a.sigmf-meta", "b.sigmf-data"] {
        fs::write(dir.join(existing), "keep").unwrap();
        let result = SigMfWriter::create(
            dir.join(existing),
            SampleFormat::Cu8,
            applied(),
            SystemTime::now(),
            Description::default(),
        );
        assert!(matches!(result, Err(SigMfError::Io(..))), "{existing}");
        assert_eq!(fs::read(dir.join(existing)).unwrap(), b"keep");
    }
}

/// Writes a `cu8` recording of `bytes` zero bytes with this metadata.
fn craft(name: &str, global: &str, captures: &str, bytes: usize) -> PathBuf {
    let path = scratch(name).join("x");
    let meta = format!(
        r#"{{"global": {{"core:version": "1.0.0", "core:datatype": "cu8", "core:sample_rate": 1e6{global}}},
            "captures": [{captures}], "annotations": []}}"#
    );
    fs::write(path.with_extension("sigmf-meta"), meta).unwrap();
    fs::write(path.with_extension("sigmf-data"), vec![0; bytes]).unwrap();
    path
}

#[test]
fn truncated_data_plays_whole_samples_and_fails_the_checksum() {
    let sha = format!(r#", "core:sha512": "{}""#, "0".repeat(128));
    let path = craft("truncated", &sha, r#"{"core:sample_start": 0}"#, 21);
    let mut source = SigMfSource::open(path).unwrap();
    let config = source.default_config();
    assert_eq!(layout(&play(&mut source, &config, 100)), [(0, 10, None)]);
    assert!(matches!(
        source.verify_checksum(),
        Err(SigMfError::ChecksumMismatch)
    ));
}

#[test]
fn a_file_that_shrinks_while_playing_is_an_io_error() {
    let path = craft("shrinks", "", r#"{"core:sample_start": 0}"#, 200);
    let mut source = SigMfSource::open(&path).unwrap();
    source.configure(&source.default_config()).unwrap();
    source.start().unwrap();
    fs::write(path.with_extension("sigmf-data"), [0; 20]).unwrap();
    let result = source.read(&mut [Sample::default(); 100], Duration::ZERO);
    assert!(matches!(result, Err(SourceError::Io(_))), "{result:?}");
}

#[test]
fn contiguous_segments_are_joined() {
    let captures = r#"{"core:sample_start": 0, "core:global_index": 7},
                      {"core:sample_start": 4, "core:global_index": 11},
                      {"core:sample_start": 6}"#;
    let mut source = SigMfSource::open(craft("joined", "", captures, 20)).unwrap();
    let config = source.default_config();
    // Without an index nothing proves that the last segment is contiguous.
    assert_eq!(
        layout(&play(&mut source, &config, 100)),
        [(0, 6, None), (6, 4, Some(None))]
    );
}

#[test]
fn unsupported_and_contradictory_metadata_is_rejected() {
    let ok = r#"{"core:sample_start": 0}"#;
    let unsupported = [
        (r#", "core:num_channels": 2"#, ok),
        (r#", "core:trailing_bytes": 4"#, ok),
        (r#", "core:dataset": "other.bin""#, ok),
        (r#", "core:metadata_only": true"#, ok),
        (r#", "core:sample_rate": 0"#, ok),
        (
            r#", "core:extensions": [{"name": "x", "version": "1", "optional": false}]"#,
            ok,
        ),
        ("", r#"{"core:sample_start": 0, "core:header_bytes": 8}"#),
        ("", ""),
    ];
    for (i, (global, captures)) in unsupported.into_iter().enumerate() {
        // A repeated key is a JSON error, so replace the default rate.
        let path = craft(&format!("unsupported{i}"), global, captures, 20);
        if global.contains("sample_rate") {
            let meta = path.with_extension("sigmf-meta");
            let json = fs::read_to_string(&meta).unwrap();
            fs::write(&meta, json.replacen(r#", "core:sample_rate": 1e6"#, "", 1)).unwrap();
        }
        let result = SigMfSource::open(path);
        assert!(
            matches!(result, Err(SigMfError::Unsupported(_))),
            "{global} {captures}: {result:?}"
        );
    }
    let invalid = [
        r#"{"core:sample_start": 11}"#,
        r#"{"core:sample_start": 5}, {"core:sample_start": 4}"#,
        r#"{"core:sample_start": 0, "core:frequency": -1}"#,
        r#"{"core:sample_start": 0, "cellscope:gain": 1e9}"#,
        r#"{"core:sample_start": 0, "core:global_index": 9}, {"core:sample_start": 5, "core:global_index": 13}"#,
        r#"{"core:sample_start": 0, "core:global_index": 18446744073709551615}"#,
    ];
    for (i, captures) in invalid.into_iter().enumerate() {
        let result = SigMfSource::open(craft(&format!("invalid{i}"), "", captures, 20));
        assert!(
            matches!(result, Err(SigMfError::Invalid(_))),
            "{captures}: {result:?}"
        );
    }
    let broken = craft("json", "", r#"{"core:sample_start": -1}"#, 20);
    assert!(matches!(
        SigMfSource::open(broken),
        Err(SigMfError::Json(..))
    ));
    let missing = SigMfSource::open(scratch("missing").join("x"));
    assert!(matches!(missing, Err(SigMfError::Io(..))));
}

/// Writes a recording of `samples` samples, all with the value `level`.
fn constant(path: &std::path::Path, mhz: u64, rate_hz: u32, samples: usize, level: f32) {
    let applied = AppliedConfig {
        center_frequency: Frequency::from_mhz(mhz).unwrap(),
        sample_rate_hz: f64::from(rate_hz),
        gain: None,
        correction_ppm: 0,
    };
    let format = SampleFormat::Cf32Le;
    let start = SystemTime::UNIX_EPOCH;
    let mut writer =
        SigMfWriter::create(path, format, applied, start, Description::default()).unwrap();
    let info = ReadInfo {
        samples,
        first_sample: 0,
        discontinuity: None,
    };
    let buf = vec![Sample::new(level, 0.0); samples];
    writer.write(&info, &buf).unwrap();
    writer.finish().unwrap();
}

#[test]
fn recordings_are_tuned_like_a_receiver() {
    let dir = scratch("recordings_are_tuned_like_a_receiver");
    let open = |name: &str| SigMfSource::open(dir.join(name)).unwrap();
    constant(&dir.join("a"), 936, 1_000_000, 10, 0.25);
    constant(&dir.join("b"), 938, 1_000_000, 20, 0.5);
    let mut both = Recordings::new(vec![open("b"), open("a")]).unwrap();

    let at = |mhz| StreamConfig::new(Frequency::from_mhz(mhz).unwrap(), 1_000_000);
    for (mhz, count, level) in [(936, 10, 0.25), (938, 20, 0.5), (936, 10, 0.25)] {
        let reads = play(&mut both, &at(mhz), 100);
        assert_eq!(layout(&reads), [(0, count, None)]);
        assert_eq!(reads[0].1, vec![Sample::new(level, 0.0); count]);
    }
    // Between the two there is nothing, and the last tuning stays.
    assert!(matches!(
        both.configure(&at(937)),
        Err(SourceError::Config(ConfigError::Frequency(_)))
    ));
    both.start().unwrap();
    // Not even the other recording can be selected while one is playing.
    assert!(matches!(
        both.configure(&at(938)),
        Err(SourceError::InvalidState(_))
    ));
    let mut buf = [Sample::default(); 100];
    assert_eq!(both.read(&mut buf, Duration::ZERO).unwrap().samples, 10);
}

#[test]
fn recordings_that_do_not_fit_together_are_rejected() {
    let dir = scratch("recordings_that_do_not_fit_together_are_rejected");
    let open = |name: &str| SigMfSource::open(dir.join(name)).unwrap();
    constant(&dir.join("a"), 936, 1_000_000, 10, 0.1);
    constant(&dir.join("same"), 936, 1_000_000, 10, 0.1);
    constant(&dir.join("fast"), 938, 2_000_000, 10, 0.1);
    let message = |sources| match Recordings::new(sources) {
        Err(SigMfError::Invalid(message)) => message,
        other => panic!("{other:?}"),
    };
    assert_eq!(message(vec![]), "no recordings");
    assert_eq!(
        message(vec![open("a"), open("same")]),
        "more than one recording at 936.000 MHz"
    );
    assert_eq!(
        message(vec![open("a"), open("fast")]),
        "the recordings have different sample rates"
    );
}

/// Samples, breaks and lost samples.
type RecordedCounts = Result<(u64, u64, u64), RecordError>;

/// Records a scripted source; returns the result and the files left behind.
fn record_mock(
    test: &str,
    script: &[MockStep],
    ms: u64,
    cancelled: bool,
) -> (RecordedCounts, Vec<String>, PathBuf) {
    let dir = scratch(test);
    let center = Frequency::from_mhz(947).unwrap();
    let mut source = MockSource::new(center, script.to_vec());
    let config = StreamConfig::new(center, MockSource::SAMPLE_RATE_HZ);
    let result = sigmf::record(
        &mut source,
        &config,
        Duration::from_millis(ms),
        dir.join("rec"),
        Description::default(),
        &AtomicBool::new(cancelled),
    );
    // Stopped, whatever happened.
    let after = source.read(&mut [Sample::default()], Duration::ZERO);
    assert!(matches!(
        after,
        Err(SourceError::InvalidState(_) | SourceError::DeviceLost(_))
    ));
    let mut files: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    let counts = result.map(|r| (r.samples, r.breaks, r.lost_samples));
    (counts, files, dir.join("rec"))
}

const BOTH_FILES: [&str; 2] = ["rec.sigmf-data", "rec.sigmf-meta"];

#[test]
fn a_source_is_recorded_for_the_requested_time() {
    use MockStep::{Lose, Samples, Stall};
    let script = [Samples(70_000), Stall, Lose(500), Samples(70_000)];
    // One millisecond is 1000 samples; only received ones count.
    let (result, files, path) = record_mock("record_time", &script, 100, false);
    assert_eq!(result.unwrap(), (100_000, 1, 500));
    assert_eq!(files, BOTH_FILES);
    let mut played = SigMfSource::open(path).unwrap();
    assert!(played.verify_checksum().unwrap());
    let config = played.default_config();
    let reads = play(&mut played, &config, 1 << 20);
    let expected = [(0, 70_000, None), (70_500, 30_000, Some(Some(500)))];
    assert_eq!(layout(&reads), expected);
}

#[test]
fn recordings_can_be_shorter_than_requested() {
    use MockStep::{Disconnect, Samples, Stall};
    // The end of a finite source.
    let (result, files, _) = record_mock("record_end", &[Samples(500)], 100, false);
    assert_eq!(result.unwrap(), (500, 0, 0));
    assert_eq!(files, BOTH_FILES);
    // What came before a failure is kept.
    let script = [Samples(500), Disconnect];
    let (result, files, path) = record_mock("record_lost", &script, 100, false);
    assert!(matches!(
        result,
        Err(RecordError::Source(SourceError::DeviceLost(_)))
    ));
    assert_eq!(files, BOTH_FILES);
    let mut played = SigMfSource::open(path).unwrap();
    let config = played.default_config();
    assert_eq!(layout(&play(&mut played, &config, 1000)), [(0, 500, None)]);
    // Nothing leaves nothing behind.
    let (result, files, _) = record_mock("record_nothing", &[Stall, Disconnect], 100, false);
    assert!(matches!(result, Err(RecordError::Source(_))));
    assert!(files.is_empty(), "{files:?}");
    let (result, files, _) = record_mock("record_cancelled", &[Samples(500)], 100, true);
    assert!(matches!(result, Err(RecordError::File(_))));
    assert!(files.is_empty(), "{files:?}");
}
