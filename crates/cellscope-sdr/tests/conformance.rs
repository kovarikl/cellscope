//! Runs the conformance suite on every source in this crate, and checks that
//! the suite rejects sources that break the contract.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test helpers: a failure should abort the test"
)]

use std::thread;
use std::time::Duration;

use cellscope_core::{Frequency, FrequencyRange};
use cellscope_sdr::sigmf::{Recordings, SigMfSource};
use cellscope_sdr::synthetic::{Scene, Tone};
use cellscope_sdr::testing::conformance::{Profile, check};
use cellscope_sdr::testing::{MockSource, MockStep};
use cellscope_sdr::{
    AppliedConfig, IqSource, ReadInfo, Sample, SourceCapabilities, SourceError, StreamConfig,
    SyntheticSource,
};

const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/golden/");

fn mhz(v: u64) -> Frequency {
    Frequency::from_mhz(v).unwrap()
}

fn synthetic(length: Option<u64>) -> SyntheticSource {
    SyntheticSource::new(Scene {
        tuning: FrequencyRange::new(mhz(925), mhz(960)).unwrap(),
        tones: vec![Tone {
            frequency: Frequency::from_hz(947_100_000),
            amplitude: 0.4,
        }],
        noise_rms: 0.05,
        seed: 7,
        length,
    })
}

fn mock(script: &[MockStep]) -> MockSource {
    MockSource::new(mhz(947), script.to_vec())
}

fn mock_config() -> StreamConfig {
    StreamConfig::new(mhz(947), MockSource::SAMPLE_RATE_HZ)
}

#[test]
fn synthetic_source_conforms() {
    let config = StreamConfig::new(mhz(947), 1_000_000);
    check(
        &mut synthetic(Some(50_001)),
        &Profile::finite(config.clone(), 50_001),
    )
    .unwrap();
    let endless = Profile {
        length: None,
        ..Profile::finite(config, 0)
    };
    check(&mut synthetic(None), &endless).unwrap();
}

#[test]
fn recordings_conform() {
    let mut cf32 = SigMfSource::open(format!("{GOLDEN}sigmf-python-cf32")).unwrap();
    let profile = Profile::finite(cf32.default_config(), 256);
    check(&mut cf32, &profile).unwrap();

    // 700 stored samples at 947.2 MHz plus 100 lost ones.
    let mut cu8 = SigMfSource::open(format!("{GOLDEN}sigmf-python-cu8")).unwrap();
    let profile = Profile::finite(cu8.default_config(), 800);
    check(&mut cu8, &profile).unwrap();

    let fresh = SigMfSource::open(format!("{GOLDEN}sigmf-python-cu8")).unwrap();
    let mut joined = Recordings::new(vec![fresh]).unwrap();
    check(&mut joined, &profile).unwrap();
}

#[test]
fn mock_with_every_recoverable_fault_conforms() {
    use MockStep::{Lose, LoseUnknown, Samples, Stall};
    let mut source = mock(&[
        Lose(3),
        Samples(100),
        Stall,
        Samples(5000),
        Lose(700),
        Stall,
        Lose(1),
        Samples(9),
        LoseUnknown,
        Samples(20_000),
    ]);
    // Unknown losses are not counted.
    let length = 3 + 100 + 5000 + 701 + 9 + 20_000;
    check(&mut source, &Profile::finite(mock_config(), length)).unwrap();
}

/// How [`Broken`] violates the contract.
#[derive(Clone, Copy, Debug)]
enum Defect {
    HidesLoss,
    WrongIndex,
    BlocksTooLong,
    ReportsNoEnd,
    ForgetsToRewind,
    AllowsReconfigure,
    ReturnsNothing,
    NotFinite,
    SlowStop,
}

/// A mock with one defect.
struct Broken {
    inner: MockSource,
    defect: Defect,
    running: bool,
    started: bool,
}

impl IqSource for Broken {
    fn capabilities(&self) -> &SourceCapabilities {
        self.inner.capabilities()
    }

    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        if matches!(self.defect, Defect::AllowsReconfigure) && self.running {
            self.inner.stop()?;
            let applied = self.inner.configure(config)?;
            self.inner.start()?;
            return Ok(applied);
        }
        self.inner.configure(config)
    }

    fn start(&mut self) -> Result<(), SourceError> {
        if matches!(self.defect, Defect::ForgetsToRewind) && self.started && !self.running {
            self.running = true;
            return Ok(());
        }
        self.inner.start()?;
        self.started = true;
        self.running = true;
        Ok(())
    }

    fn read(&mut self, buf: &mut [Sample], timeout: Duration) -> Result<ReadInfo, SourceError> {
        let mut info = match self.inner.read(buf, timeout) {
            Err(SourceError::EndOfStream) if matches!(self.defect, Defect::ReportsNoEnd) => {
                return Err(SourceError::Timeout);
            }
            other => other?,
        };
        match self.defect {
            Defect::HidesLoss => info.discontinuity = None,
            Defect::WrongIndex if info.first_sample > 0 => info.first_sample -= 1,
            Defect::BlocksTooLong if !buf.is_empty() => {
                thread::sleep(timeout + Duration::from_millis(150));
            }
            Defect::ReturnsNothing => info.samples = 0,
            Defect::NotFinite if !buf.is_empty() => buf[0].im = f32::NAN,
            _ => {}
        }
        Ok(info)
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        if matches!(self.defect, Defect::SlowStop) && self.running {
            thread::sleep(Duration::from_millis(150));
        }
        self.running = false;
        if matches!(self.defect, Defect::ForgetsToRewind) {
            return Ok(());
        }
        self.inner.stop()
    }
}

#[test]
fn defects_are_detected() {
    use MockStep::{Lose, Samples};
    let script = [Samples(3000), Lose(10), Samples(3000)];
    let profile = Profile::finite(mock_config(), 6010);
    check(&mut mock(&script), &profile).unwrap();
    for (defect, message) in [
        (Defect::HidesLoss, "expected first sample"),
        (Defect::WrongIndex, "expected first sample"),
        (Defect::BlocksTooLong, "took"),
        (Defect::ReportsNoEnd, "expected EndOfStream"),
        (Defect::ForgetsToRewind, "expected InvalidState"),
        (Defect::AllowsReconfigure, "configure while running"),
        (Defect::ReturnsNothing, "read returned 0"),
        (Defect::NotFinite, "non-finite"),
        (Defect::SlowStop, "stop took"),
    ] {
        let mut source = Broken {
            inner: mock(&script),
            defect,
            running: false,
            started: false,
        };
        let violation = check(&mut source, &profile)
            .expect_err(&format!("{defect:?} was not detected"))
            .to_string();
        assert!(violation.contains(message), "{defect:?}: {violation}");
    }
}

#[test]
fn a_wrong_expected_length_is_detected() {
    for wrong in [99, 101] {
        let mut source = mock(&[MockStep::Samples(100)]);
        check(&mut source, &Profile::finite(mock_config(), wrong)).unwrap_err();
    }
}

#[test]
fn mock_delivers_losses_and_errors_where_scripted() {
    use MockStep::{Disconnect, Lose, Samples, Stall};
    let mut source = mock(&[Samples(10), Lose(5), Samples(10), Stall, Disconnect]);
    source.configure(&mock_config()).unwrap();
    source.start().unwrap();
    let mut buf = [Sample::default(); 64];
    let timeout = Duration::from_millis(5);

    // The loss splits the reads although the buffer has room for both parts.
    let first = source.read(&mut buf, timeout).unwrap();
    assert_eq!((first.samples, first.first_sample), (10, 0));
    assert_eq!(first.discontinuity, None);
    let second = source.read(&mut buf, timeout).unwrap();
    assert_eq!((second.samples, second.first_sample), (10, 15));
    assert_eq!(second.discontinuity.unwrap().lost_samples, Some(5));
    assert_eq!(buf[0], MockSource::sample_at(15));

    let stall = source.read(&mut buf, timeout).unwrap_err();
    assert!(matches!(stall, SourceError::Timeout) && stall.is_transient());
    let lost = source.read(&mut buf, timeout).unwrap_err();
    assert!(matches!(lost, SourceError::DeviceLost(_)) && !lost.is_transient());

    // Fatal: only stopping still works.
    source.stop().unwrap();
    for result in [
        source.start(),
        source.configure(&mock_config()).map(drop),
        source.read(&mut buf, timeout).map(drop),
    ] {
        assert!(matches!(result, Err(SourceError::DeviceLost(_))));
    }
}
