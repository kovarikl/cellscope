//! `cellscope` command-line interface.
//!
//! This binary is a presentation layer: it parses arguments, sets up
//! logging, calls library crates and formats their results. Reusable logic
//! belongs in the library crates (see `docs/architecture/overview.md`).

mod args;
mod interrupt;
mod live;
mod output;
mod record;
mod scan;

use std::io::{self, Write};
use std::process::ExitCode;

use cellscope_gsm::{Arfcn, Band};
use cellscope_scanner::export::Report;
use cellscope_scanner::{FinishReason, ScanResult};
use clap::Parser;
use tracing::level_filters::LevelFilter;

use args::{Cli, Command, Format};

fn init_logging(verbose: u8) {
    let level = match verbose {
        0 => LevelFilter::WARN,
        1 => LevelFilter::INFO,
        2 => LevelFilter::DEBUG,
        _ => LevelFilter::TRACE,
    };
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(io::stderr)
        .init();
}

fn write_bands(out: &mut impl Write) -> io::Result<()> {
    writeln!(
        out,
        "{:<9} {:<11} {:>8}  {:<29} ARFCNs",
        "ID", "BAND", "CHANNELS", "DOWNLINK BAND"
    )?;
    for band in Band::ALL {
        let mut runs = Vec::new();
        let mut iter = band.arfcns().peekable();
        while let Some(first) = iter.next() {
            let mut last = first;
            while let Some(&next) = iter.peek() {
                if next.get() != last.get() + 1 {
                    break;
                }
                last = next;
                iter.next();
            }
            runs.push(format!("{first}-{last}"));
        }
        writeln!(
            out,
            "{:<9} {:<11} {:>8}  {:<29} {}",
            band.id(),
            band.name(),
            band.channel_count(),
            band.downlink_band().to_string(),
            runs.join(", ")
        )?;
    }
    Ok(())
}

/// Why a command did not succeed.
enum Failure {
    /// To be told to the user.
    Message(String),
    /// Ctrl-C. The results so far have been written.
    Interrupted,
    /// Whoever read the output has stopped, as `head` does.
    OutputClosed,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<io::Error> for Failure {
    /// For errors on stdout.
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::BrokenPipe {
            Self::OutputClosed
        } else {
            Self::Message(format!("writing the output failed: {error}"))
        }
    }
}

fn write_arfcn(arfcn: u16, band: Band, out: &mut impl Write) -> Result<(), Failure> {
    let n = Arfcn::new(arfcn).ok_or_else(|| format!("ARFCN {arfcn} is out of range 0-1023"))?;
    let (Some(ul), Some(dl)) = (band.uplink(n), band.downlink(n)) else {
        return Err(format!("ARFCN {arfcn} is not defined in {band}").into());
    };
    tracing::debug!(%band, arfcn, "resolved ARFCN");
    writeln!(
        out,
        "band:     {band}\narfcn:    {n}\nuplink:   {ul}\ndownlink: {dl}"
    )?;
    Ok(())
}

fn write_devices(devices: &[live::Device], out: &mut impl Write) -> Result<(), Failure> {
    if devices.is_empty() {
        let _ = writeln!(io::stderr(), "no receiver found");
    }
    for device in devices {
        let live::Device {
            index,
            name,
            serial,
            capabilities,
        } = device;
        writeln!(out, "{index}: {name}, serial number {serial}")?;
        let capabilities = match capabilities {
            Ok(capabilities) => capabilities,
            Err(error) => {
                writeln!(out, "   cannot be used: {error}")?;
                continue;
            }
        };
        let list = |items: Vec<String>| items.join(", ");
        let tuning = capabilities.tuning.ranges().iter();
        writeln!(
            out,
            "   tuning: {}",
            list(tuning.map(ToString::to_string).collect())
        )?;
        let rates = capabilities.sample_rates_hz.iter();
        let rates = rates.map(|r| format!("{} - {} Hz", r.start(), r.end()));
        writeln!(out, "   sample rates: {}", list(rates.collect()))?;
        let gains = capabilities.gain.steps().iter();
        let mut gains: Vec<_> = gains.map(|gain| format!("{:.1}", gain.as_db())).collect();
        if capabilities.gain.automatic() {
            gains.push("auto".to_owned());
        }
        writeln!(out, "   gains in dB: {}", list(gains))?;
    }
    Ok(())
}

/// Writes what a scan found, also if it ended early.
fn write_result(
    result: &ScanResult,
    report: &Report,
    format: Format,
    out: &mut impl Write,
) -> Result<(), Failure> {
    match format {
        Format::Table => output::table(result, out)?,
        Format::Json => output::json(report, out)?,
        Format::Csv => output::csv(report, out)?,
    }
    out.flush()?;
    match &result.reason {
        FinishReason::Completed => Ok(()),
        FinishReason::Cancelled => Err(Failure::Interrupted),
        FinishReason::Failed(error) => Err(error.to_string().into()),
    }
}

fn run(cli: Cli, out: &mut impl Write) -> Result<(), Failure> {
    let interrupt = || interrupt::flag().map_err(|e| format!("cannot handle Ctrl-C: {e}"));
    match cli.command {
        Command::Scan(args) => {
            let result = scan::live(&args, &*interrupt()?)?;
            write_result(&result, &Report::new(&result), args.output.format, out)
        }
        Command::Replay(args) => {
            let result = scan::replay(&args, &*interrupt()?)?;
            let report = Report::new(&result).without_times();
            write_result(&result, &report, args.output.format, out)
        }
        Command::Devices => write_devices(&live::devices()?, out),
        Command::Record(args) => {
            let mut receiver = live::open(args.receiver.device)?;
            let source = receiver.source.as_mut();
            record::run(&args, &receiver.name, source, &*interrupt()?, out)
        }
        Command::Bands => Ok(write_bands(out)?),
        Command::Arfcn { arfcn, band } => write_arfcn(arfcn, band.into(), out),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    init_logging(cli.verbose);
    match run(cli, &mut io::stdout().lock()) {
        Ok(()) | Err(Failure::OutputClosed) => ExitCode::SUCCESS,
        Err(Failure::Interrupted) => ExitCode::from(interrupt::EXIT_STATUS),
        Err(Failure::Message(message)) => {
            // Not through the log, which has its own format and level.
            let _ = writeln!(io::stderr(), "error: {message}");
            ExitCode::FAILURE
        }
    }
}
