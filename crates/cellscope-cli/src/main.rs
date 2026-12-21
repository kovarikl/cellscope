//! `cellscope` command-line interface.
//!
//! This binary is a presentation layer: it parses arguments, sets up
//! logging, calls library crates and formats their results. Reusable logic
//! belongs in the library crates (see `docs/architecture/overview.md`).

use std::io::{self, Write};
use std::process::ExitCode;

use cellscope_gsm::{Arfcn, Band};
use clap::{Parser, Subcommand, ValueEnum};
use tracing::level_filters::LevelFilter;

/// Passive, receive-only GSM cell scanner.
#[derive(Debug, Parser)]
#[command(name = "cellscope", version, about, propagate_version = true)]
struct Cli {
    /// Increase log verbosity on stderr (-v: info, -vv: debug, -vvv: trace).
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    verbose: u8,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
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

/// CLI spelling of [`Band`]; keeps `clap` out of the library crates.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum BandArg {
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

fn run(cli: Cli, out: &mut impl Write) -> Result<(), String> {
    match cli.command {
        Command::Bands => write_bands(out).map_err(|e| e.to_string()),
        Command::Arfcn { arfcn, band } => {
            let band = Band::from(band);
            let n =
                Arfcn::new(arfcn).ok_or_else(|| format!("ARFCN {arfcn} is out of range 0-1023"))?;
            let (Some(ul), Some(dl)) = (band.uplink(n), band.downlink(n)) else {
                return Err(format!("ARFCN {arfcn} is not defined in {band}"));
            };
            tracing::debug!(%band, arfcn, "resolved ARFCN");
            writeln!(
                out,
                "band:     {band}\narfcn:    {n}\nuplink:   {ul}\ndownlink: {dl}"
            )
            .map_err(|e| e.to_string())
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    init_logging(cli.verbose);
    let stdout = io::stdout();
    match run(cli, &mut stdout.lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            tracing::error!("{message}");
            // Always tell the user, even when logging is filtered.
            let _ = writeln!(io::stderr(), "error: {message}");
            ExitCode::FAILURE
        }
    }
}
