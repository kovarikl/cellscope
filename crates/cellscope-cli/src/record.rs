//! `record`: one library call per centre frequency.

use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use cellscope_core::Frequency;
use cellscope_scanner::SurveyPlan;
use cellscope_sdr::sigmf::{self, Description, RecordError, SigMfError};
use cellscope_sdr::{IqSource, StreamConfig};

use crate::Failure;
use crate::args::RecordArgs;

/// Records everything that `args` asks for, and writes the names of the
/// recordings to `out`.
pub(crate) fn run(
    args: &RecordArgs,
    receiver: &str,
    source: &mut dyn IqSource,
    interrupted: &AtomicBool,
    out: &mut impl Write,
) -> Result<(), Failure> {
    for (center, name) in targets(args, source)? {
        let config = stream_config(args, center);
        let description = Description {
            hw: Some(receiver.to_owned()),
            description: args.description.clone(),
            ..Description::default()
        };
        let duration = args.duration;
        let result = sigmf::record(source, &config, duration, &name, description, interrupted);
        let recorded = match result {
            Ok(recorded) => recorded,
            // Interrupted before the first sample: there is no recording to keep.
            Err(RecordError::File(SigMfError::Invalid(_)))
                if interrupted.load(Ordering::Relaxed) =>
            {
                return Err(Failure::Interrupted);
            }
            Err(error) => return Err(format!("{center}: {error}").into()),
        };
        // Sample counts are far below 2^53, so the conversion is exact.
        #[allow(clippy::cast_precision_loss)]
        let seconds = recorded.samples as f64 / recorded.applied.sample_rate_hz;
        let _ = writeln!(
            io::stderr(),
            "{center}: {seconds:.2} s, {} breaks, {} samples lost",
            recorded.breaks,
            recorded.lost_samples
        );
        writeln!(out, "{}", name.display())?;
        out.flush()?;
        if interrupted.load(Ordering::Relaxed) {
            return Err(Failure::Interrupted);
        }
    }
    Ok(())
}

fn stream_config(args: &RecordArgs, center: Frequency) -> StreamConfig {
    StreamConfig {
        center_frequency: center,
        sample_rate_hz: args.receiver.sample_rate,
        gain: Some(args.receiver.gain),
        correction_ppm: args.receiver.ppm,
    }
}

/// The centre frequencies and the names of their recordings.
fn targets(args: &RecordArgs, source: &dyn IqSource) -> Result<Vec<(Frequency, PathBuf)>, Failure> {
    if let Some(center) = args.frequency {
        return Ok(vec![(center, args.name.clone())]);
    }
    let band = args.band.ok_or_else(|| "nothing to record".to_owned())?;
    let rate_hz = args.receiver.sample_rate;
    let plan = SurveyPlan::new(band.into(), source.capabilities(), rate_hz)
        .map_err(|error| error.to_string())?;
    if plan.hops.is_empty() {
        return Err(format!("the receiver cannot tune to {}", plan.band).into());
    }
    let hops = plan.hops.iter().map(|hop| {
        let mut name = args.name.as_os_str().to_owned();
        name.push(format!("-{}", hop.center.as_hz() / 1000));
        (hop.center, PathBuf::from(name))
    });
    Ok(hops.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::{Cli, Command};
    use cellscope_core::FrequencyRange;
    use cellscope_sdr::SyntheticSource;
    use cellscope_sdr::sigmf::SigMfSource;
    use cellscope_sdr::synthetic::Scene;
    use clap::Parser;
    use std::path::Path;

    /// Runs `cellscope record` on a noise source that tunes from 24 to 1766 MHz.
    fn record(name: &Path, options: &str, interrupted: bool) -> (Result<(), Failure>, Vec<String>) {
        let name = name.to_str().unwrap();
        let command = ["cellscope", "record", name];
        let cli = Cli::parse_from(command.into_iter().chain(options.split(' ')));
        let Command::Record(mut args) = cli.command else {
            unreachable!("record")
        };
        let mhz = |v| Frequency::from_mhz(v).unwrap();
        let mut source = SyntheticSource::new(Scene {
            tuning: FrequencyRange::new(mhz(24), mhz(1766)).unwrap(),
            tones: Vec::new(),
            noise_rms: 0.1,
            seed: 1,
            length: None,
        });
        // The synthetic source has no gain control.
        args.receiver.gain = cellscope_sdr::GainSetting::Automatic;
        let mut out = Vec::new();
        let interrupted = AtomicBool::new(interrupted);
        let mut without_gain = NoGain(&mut source);
        let result = run(
            &args,
            "Synthetic",
            &mut without_gain,
            &interrupted,
            &mut out,
        );
        let names = String::from_utf8(out).unwrap();
        (result, names.lines().map(str::to_owned).collect())
    }

    /// Ignores the gain in requests.
    struct NoGain<'a>(&'a mut SyntheticSource);

    impl IqSource for NoGain<'_> {
        fn capabilities(&self) -> &cellscope_sdr::SourceCapabilities {
            self.0.capabilities()
        }
        fn configure(
            &mut self,
            config: &StreamConfig,
        ) -> Result<cellscope_sdr::AppliedConfig, cellscope_sdr::SourceError> {
            self.0.configure(&StreamConfig {
                gain: None,
                ..config.clone()
            })
        }
        fn start(&mut self) -> Result<(), cellscope_sdr::SourceError> {
            self.0.start()
        }
        fn read(
            &mut self,
            buf: &mut [cellscope_sdr::Sample],
            timeout: std::time::Duration,
        ) -> Result<cellscope_sdr::ReadInfo, cellscope_sdr::SourceError> {
            self.0.read(buf, timeout)
        }
        fn stop(&mut self) -> Result<(), cellscope_sdr::SourceError> {
            self.0.stop()
        }
    }

    fn scratch(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cellscope-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_band_is_recorded_like_it_is_scanned() {
        let dir = scratch("record-band");
        let (result, names) = record(&dir.join("x"), "--band egsm900 --duration 0.002", false);
        assert!(result.is_ok());
        // The hops of a scan of E-GSM 900 at 2.4 MS/s.
        assert_eq!(names.len(), 18);
        for (i, name) in names.iter().enumerate() {
            let khz = 926_100 + 2000 * i as u64;
            assert!(name.ends_with(&format!("x-{khz}")), "{name}");
            let recording = SigMfSource::open(name).unwrap();
            let center = Frequency::from_khz(khz).unwrap();
            assert_eq!(recording.center_frequencies(), [center]);
            assert!(recording.verify_checksum().unwrap());
            let hw = recording.metadata().global.hw.as_deref();
            assert_eq!(hw, Some("Synthetic"));
        }
        // Nothing is overwritten.
        let (again, names) = record(&dir.join("x"), "--band egsm900 --duration 0.002", false);
        assert!(matches!(again, Err(Failure::Message(m)) if m.contains("exists")));
        assert!(names.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_options_reach_the_receiver() {
        let options = "record x --frequency 947 --gain 20.7 --ppm -3 --sample-rate 1200000";
        let cli = Cli::parse_from(["cellscope"].into_iter().chain(options.split(' ')));
        let Command::Record(args) = cli.command else {
            unreachable!("record")
        };
        let center = Frequency::from_mhz(947).unwrap();
        let mut expected = StreamConfig::new(center, 1_200_000);
        let gain = cellscope_sdr::Gain::from_tenths_db(207);
        expected.gain = Some(cellscope_sdr::GainSetting::Manual(gain));
        expected.correction_ppm = -3;
        assert_eq!(stream_config(&args, center), expected);
    }

    #[test]
    fn an_interrupted_recording_is_not_an_error() {
        let dir = scratch("record-interrupted");
        let (result, names) = record(&dir.join("x"), "--band egsm900", true);
        assert!(matches!(result, Err(Failure::Interrupted)));
        assert!(names.is_empty());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn one_frequency_is_recorded_under_the_given_name() {
        let dir = scratch("record-one");
        let (result, names) = record(
            &dir.join("y"),
            "--frequency 947.1 --duration 0.01 --description demo",
            false,
        );
        assert!(result.is_ok());
        assert_eq!(names, [dir.join("y").to_str().unwrap()]);
        let bytes = std::fs::metadata(dir.join("y.sigmf-data")).unwrap().len();
        let recording = SigMfSource::open(dir.join("y")).unwrap();
        let description = recording.metadata().global.description.as_deref();
        assert_eq!(description, Some("demo"));
        // 10 ms at 2.4 MS/s, 8 bytes per sample.
        assert_eq!(bytes, 24_000 * 8);
        let (result, _) = record(&dir.join("z"), "--frequency 2000", false);
        assert!(matches!(result, Err(Failure::Message(m)) if m.contains("2000.000 MHz")));
        let (result, _) = record(&dir.join("z"), "--band dcs1800", false);
        assert!(matches!(result, Err(Failure::Message(m)) if m.contains("cannot tune")));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
