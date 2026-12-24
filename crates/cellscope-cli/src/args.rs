//! The command line.

use std::path::PathBuf;
use std::time::Duration;

use cellscope_core::Frequency;
use cellscope_gsm::Band;
use cellscope_sdr::{Gain, GainSetting};
use clap::{Args, Parser, Subcommand, ValueEnum};

/// Passive, receive-only GSM cell scanner.
#[derive(Debug, Parser)]
#[command(name = "cellscope", version, about, propagate_version = true)]
pub(crate) struct Cli {
    /// Increase log verbosity on stderr (-v: info, -vv: debug, -vvv: trace).
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    pub(crate) verbose: u8,

    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Scan bands for cells with an RTL-SDR.
    ///
    /// The cells go to stdout, progress to stderr. Ctrl-C ends the scan early
    /// and prints the cells found so far.
    ///
    /// The result reveals where you are: think before you publish it.
    Scan(ScanArgs),
    /// Scan recordings for cells.
    ///
    /// Takes `SigMF` recordings with one or more centre frequencies and treats
    /// them like a receiver that can be tuned to each. All need the same sample
    /// rate. The result is the same every time and contains no times.
    Replay(ReplayArgs),
    /// List the attached receivers with their settings.
    Devices,
    /// Record samples with an RTL-SDR to `SigMF` files.
    ///
    /// Records one centre frequency, or all that a scan of a band visits, one
    /// file each. `replay` takes them. The names of the recordings go to stdout.
    /// Ctrl-C ends the recording early and keeps it.
    ///
    /// Recordings reveal where they were made: think before you publish them.
    Record(RecordArgs),
    /// List GSM bands with a fixed ARFCN designation (3GPP TS 45.005 Table 2-2).
    Bands,
    /// Show the uplink and downlink carrier frequency of an ARFCN.
    Arfcn {
        /// Channel number (0-1023).
        arfcn: u16,
        /// Band used to interpret the ARFCN.
        #[arg(long, value_enum, default_value_t = BandArg::Egsm900)]
        band: BandArg,
    },
}

#[derive(Debug, Args)]
pub(crate) struct ScanArgs {
    #[command(flatten)]
    pub(crate) receiver: ReceiverArgs,
    #[command(flatten)]
    pub(crate) selection: SelectionArgs,
    /// Seconds to receive for decoding at each centre frequency, at most 20.
    ///
    /// 2 seconds hold every message with the identity of a cell and its
    /// neighbours. Longer times help with weak cells.
    #[arg(long, value_name = "SECONDS", value_parser = seconds, default_value = "2")]
    pub(crate) dwell: Duration,
    #[command(flatten)]
    pub(crate) output: OutputArgs,
}

#[derive(Debug, Args)]
pub(crate) struct ReplayArgs {
    /// Recordings: `.sigmf-meta` or `.sigmf-data` files, or their common name.
    /// The first 20 seconds at each centre frequency are used.
    #[arg(required = true, value_name = "RECORDING")]
    pub(crate) recordings: Vec<PathBuf>,
    #[command(flatten)]
    pub(crate) selection: SelectionArgs,
    #[command(flatten)]
    pub(crate) output: OutputArgs,
}

#[derive(Debug, Args)]
#[command(group = clap::ArgGroup::new("what").required(true).args(["frequency", "band"]))]
pub(crate) struct RecordArgs {
    /// Name of the recording without extension. With --band, the centre frequency
    /// in kHz is appended to it. Existing files are never overwritten.
    #[arg(value_name = "NAME")]
    pub(crate) name: PathBuf,
    /// Centre frequency in MHz.
    #[arg(long, value_name = "MHZ", value_parser = megahertz)]
    pub(crate) frequency: Option<Frequency>,
    /// Record the whole band.
    #[arg(long, value_enum)]
    pub(crate) band: Option<BandArg>,
    /// Seconds to record at each centre frequency. A second takes 4.8 MB at the
    /// default sample rate.
    #[arg(long, value_name = "SECONDS", value_parser = seconds, default_value = "2")]
    pub(crate) duration: Duration,
    /// Text to store in the recording.
    #[arg(long, value_name = "TEXT")]
    pub(crate) description: Option<String>,
    #[command(flatten)]
    pub(crate) receiver: ReceiverArgs,
}

/// How to write the result.
#[derive(Debug, Args)]
pub(crate) struct OutputArgs {
    /// Format of the result. JSON has all details, CSV one line per cell.
    #[arg(long, value_enum, default_value_t = Format::Table)]
    pub(crate) format: Format,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Format {
    /// Columns for reading. Not for other programs: they can change.
    Table,
    /// Everything that is known about each cell.
    Json,
    /// One line per cell.
    Csv,
}

/// What to look for.
#[derive(Debug, Args)]
pub(crate) struct SelectionArgs {
    /// Bands to scan, separated by commas. They must not overlap.
    #[arg(long, value_enum, value_delimiter = ',', default_value = "egsm900")]
    pub(crate) band: Vec<BandArg>,
    /// Decode every channel, not only those that stand out from the noise.
    ///
    /// Takes about twice as long on a whole band, and finds some weak cells more.
    #[arg(long)]
    pub(crate) all_channels: bool,
}

/// Which receiver, and its settings.
#[derive(Debug, Args)]
pub(crate) struct ReceiverArgs {
    /// Index of the receiver.
    #[arg(long, value_name = "INDEX", default_value_t = 0)]
    pub(crate) device: usize,
    /// Gain in dB, or "auto". The receiver uses its nearest step. With "auto",
    /// levels are not comparable.
    #[arg(long, value_name = "DB", value_parser = gain, default_value = "40")]
    pub(crate) gain: GainSetting,
    /// Correction of the receiver's oscillator in parts per million.
    #[arg(
        long,
        value_name = "PPM",
        allow_negative_numbers = true,
        default_value_t = 0
    )]
    pub(crate) ppm: i32,
    /// Samples per second.
    #[arg(long, value_name = "HZ", default_value_t = 2_400_000)]
    pub(crate) sample_rate: u32,
}

/// CLI spelling of [`Band`]; keeps `clap` out of the library crates.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum BandArg {
    Gsm450,
    Gsm480,
    Gsm850,
    Pgsm900,
    Egsm900,
    Rgsm900,
    Ergsm900,
    Dcs1800,
    Pcs1900,
}

impl From<BandArg> for Band {
    fn from(b: BandArg) -> Self {
        match b {
            BandArg::Gsm450 => Self::Gsm450,
            BandArg::Gsm480 => Self::Gsm480,
            BandArg::Gsm850 => Self::Gsm850,
            BandArg::Pgsm900 => Self::PGsm900,
            BandArg::Egsm900 => Self::EGsm900,
            BandArg::Rgsm900 => Self::RGsm900,
            BandArg::Ergsm900 => Self::ErGsm900,
            BandArg::Dcs1800 => Self::Dcs1800,
            BandArg::Pcs1900 => Self::Pcs1900,
        }
    }
}

fn seconds(text: &str) -> Result<Duration, String> {
    let seconds: f64 = text.parse().map_err(|_| "not a number".to_owned())?;
    Duration::try_from_secs_f64(seconds).map_err(|e| e.to_string())
}

/// Whole hertz, given in megahertz.
fn megahertz(text: &str) -> Result<Frequency, String> {
    let mhz: f64 = text.parse().map_err(|_| "not a number".to_owned())?;
    if !(0.001..=100_000.0).contains(&mhz) {
        return Err("not between 0.001 and 100000 MHz".to_owned());
    }
    // In range by the check above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let hz = (mhz * 1e6).round() as u64;
    Ok(Frequency::from_hz(hz))
}

fn gain(text: &str) -> Result<GainSetting, String> {
    if text == "auto" {
        return Ok(GainSetting::Automatic);
    }
    let db: f64 = text
        .parse()
        .map_err(|_| "neither a number nor \"auto\"".to_owned())?;
    if !(0.0..=100.0).contains(&db) {
        return Err("not between 0 and 100 dB".to_owned());
    }
    // In range by the check above.
    #[allow(clippy::cast_possible_truncation)]
    let tenths = (db * 10.0).round() as i32;
    Ok(GainSetting::Manual(Gain::from_tenths_db(tenths)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_command_line_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn gains_and_times_are_parsed() {
        let manual = |tenths| Ok(GainSetting::Manual(Gain::from_tenths_db(tenths)));
        assert_eq!(gain("40.2"), manual(402));
        assert_eq!(gain("0"), manual(0));
        assert_eq!(gain("auto"), Ok(GainSetting::Automatic));
        for wrong in ["", "x", "-1", "101", "NaN", "inf"] {
            assert!(gain(wrong).is_err(), "{wrong}");
        }
        assert_eq!(megahertz("935.2"), Ok(Frequency::from_hz(935_200_000)));
        assert_eq!(megahertz("947.100001"), Ok(Frequency::from_hz(947_100_001)));
        for wrong in ["", "x", "0", "-1", "947100000", "NaN"] {
            assert!(megahertz(wrong).is_err(), "{wrong}");
        }
        assert_eq!(seconds("0.5"), Ok(Duration::from_millis(500)));
        for wrong in ["", "x", "-1", "NaN", "inf"] {
            assert!(seconds(wrong).is_err(), "{wrong}");
        }
    }
}
