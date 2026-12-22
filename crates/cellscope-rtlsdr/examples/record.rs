//! Records IQ samples from an RTL-SDR to a `SigMF` file.
//!
//! ```sh
//! cargo run --release -p cellscope-rtlsdr --example record -- \
//!     <output base name> <centre Hz> <rate Hz> <seconds> [gain dB | auto] [ppm]
//! ```
//!
//! A development tool until the `cellscope record` command exists (M7). Keep
//! recordings in `fixtures/local/`, which Git ignores.

#![allow(clippy::print_stdout, reason = "command-line tool")]

use std::error::Error;
use std::time::{Duration, SystemTime};

use cellscope_core::Frequency;
use cellscope_rtlsdr::{RtlSdrSource, devices};
use cellscope_sdr::sigmf::{Description, SigMfWriter};
use cellscope_sdr::{Gain, GainSetting, IqSource, Sample, StreamConfig};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, center, rate, seconds, options @ ..] = args.as_slice() else {
        return Err("usage: record <path> <centre Hz> <rate Hz> <seconds> [gain dB] [ppm]".into());
    };
    let mut config = StreamConfig::new(Frequency::from_hz(center.parse()?), rate.parse()?);
    if let Some(ppm) = options.get(1) {
        config.correction_ppm = ppm.parse()?;
    }
    if let Some(gain) = options.first().filter(|gain| *gain != "auto") {
        let db: f64 = gain.parse()?;
        // Out-of-range values saturate and are then rejected by the source.
        #[allow(clippy::cast_possible_truncation)]
        let gain = Gain::from_tenths_db((db * 10.0).round() as i32);
        config.gain = Some(GainSetting::Manual(gain));
    }

    let devices = devices()?;
    let device = devices.first().ok_or("no RTL-SDR found")?;
    let mut source = RtlSdrSource::open(device.index)?;
    let applied = source.configure(&config)?;
    println!("{} {}: {applied:?}", device.manufacturer, device.product);

    let description = Description {
        hw: Some(format!("{} {}", device.manufacturer, device.product)),
        ..Description::default()
    };
    let format = source.capabilities().native_format;
    source.start()?;
    let start = SystemTime::now();
    let mut writer = SigMfWriter::create(path, format, applied, start, description)?;
    let mut left = seconds.parse::<u64>()? * u64::from(config.sample_rate_hz);
    let mut buf = vec![Sample::default(); 65_536];
    let mut lost = 0;
    while left > 0 {
        let size = usize::try_from(left).map_or(buf.len(), |left| left.min(buf.len()));
        let info = source.read(&mut buf[..size], Duration::from_secs(1))?;
        if let Some(gap) = info.discontinuity {
            lost += gap.lost_samples.unwrap_or(0);
        }
        writer.write(&info, &buf)?;
        left -= info.samples as u64;
    }
    source.stop()?;
    writer.finish()?;
    println!("done, {lost} samples dropped");
    Ok(())
}
