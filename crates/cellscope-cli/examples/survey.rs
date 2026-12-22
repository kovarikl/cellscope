//! Surveys a band for GSM carriers, in recordings or on a live RTL-SDR.
//!
//! ```sh
//! cargo run --release -p cellscope-cli --example survey -- egsm900 <recording>...
//! cargo run --release -p cellscope-cli --features rtlsdr --example survey -- \
//!     egsm900 --live <gain dB>
//! ```
//!
//! Recordings are `SigMF` files, one or more centre frequencies each, all with
//! the same sample rate and gain. A development tool until `cellscope scan`
//! exists (M7).

#![allow(clippy::print_stdout, reason = "command-line tool")]

use std::error::Error;
use std::time::Instant;

use cellscope_gsm::Band;
use cellscope_scanner::{ChannelLevel, DetectionConfig, SurveyConfig, SurveyPlan, detect, survey};
use cellscope_sdr::IqSource;
use cellscope_sdr::sigmf::SigMfSource;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: survey <band> (<recording>... | --live <gain dB>)";
    let (band, inputs) = args.split_first().ok_or(usage)?;
    let band = Band::from_id(band).ok_or("unknown band; see `cellscope bands`")?;

    let mut levels = Vec::new();
    match inputs {
        [] => return Err(usage.into()),
        [live, gain] if live == "--live" => levels = survey_live(band, gain)?,
        recordings => {
            for path in recordings {
                let mut source = SigMfSource::open(path)?;
                let sample_rate_hz = source.default_config().sample_rate_hz;
                let config = SurveyConfig {
                    sample_rate_hz,
                    ..SurveyConfig::default()
                };
                levels.extend(run(band, &mut source, &config)?);
            }
            levels.sort_by_key(|l: &ChannelLevel| l.channel.frequency);
            levels.dedup_by_key(|l| l.channel);
        }
    }

    println!(
        "{} of {} channels measured",
        levels.len(),
        band.channel_count()
    );
    println!("ARFCN  downlink       level       above floor  shape");
    for c in detect::detect(&levels, &DetectionConfig::default()) {
        println!(
            "{:>5}  {}  {:6.1} dBFS  {:5.1} dB     {:?}",
            c.channel.arfcn, c.channel.frequency, c.level_dbfs, c.above_floor_db, c.shape
        );
    }
    Ok(())
}

fn run(
    band: Band,
    source: &mut dyn IqSource,
    config: &SurveyConfig,
) -> Result<Vec<ChannelLevel>, Box<dyn Error>> {
    let plan = SurveyPlan::new(band, source.capabilities(), config.sample_rate_hz)?;
    let start = Instant::now();
    let result = survey::survey(source, &plan, config)?;
    let breaks: u32 = result.hops.iter().map(|h| h.discontinuities).sum();
    println!(
        "{} hops in {:.2} s, {breaks} breaks",
        plan.hops.len(),
        start.elapsed().as_secs_f64()
    );
    Ok(result.levels)
}

#[cfg(feature = "rtlsdr")]
fn survey_live(band: Band, gain_db: &str) -> Result<Vec<ChannelLevel>, Box<dyn Error>> {
    use cellscope_rtlsdr::{RtlSdrSource, devices};
    use cellscope_sdr::{Gain, GainSetting};

    // Out-of-range values saturate and are then rejected by the source.
    #[allow(clippy::cast_possible_truncation)]
    let tenths = (gain_db.parse::<f64>()? * 10.0).round() as i32;
    let config = SurveyConfig {
        gain: Some(GainSetting::Manual(Gain::from_tenths_db(tenths))),
        ..SurveyConfig::default()
    };
    let device = devices()?.into_iter().next().ok_or("no RTL-SDR found")?;
    let mut source = RtlSdrSource::open(device.index)?;
    run(band, &mut source, &config)
}

#[cfg(not(feature = "rtlsdr"))]
fn survey_live(_band: Band, _gain_db: &str) -> Result<Vec<ChannelLevel>, Box<dyn Error>> {
    Err("built without live reception; add `--features rtlsdr`".into())
}
