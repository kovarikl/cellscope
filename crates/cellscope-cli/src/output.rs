//! Results on stdout.

use std::fmt::Display;
use std::io::{self, Write};

use cellscope_scanner::export::{Cell, Report, SCHEMA_VERSION};
use cellscope_scanner::{CellObservation, ScanResult};

/// Writes the cells as an aligned table, by frequency.
pub(crate) fn table(result: &ScanResult, out: &mut impl Write) -> io::Result<()> {
    writeln!(
        out,
        "ARFCN  DOWNLINK     BSIC   dBFS  OFFSET Hz  MCC  MNC    LAC     CI  BLOCKS  NEIGHBOURS"
    )?;
    for cell in result.cells_by_frequency() {
        row(cell, out)?;
    }
    Ok(())
}

fn row(cell: &CellObservation, out: &mut impl Write) -> io::Result<()> {
    let area = cell.location_area();
    let quality = &cell.quality;
    // "+": the list is known to be incomplete.
    let neighbours = cell.neighbours().map(|list| {
        let more = if list.complete { "" } else { "+" };
        format!("{}{more}", list.arfcns.len())
    });
    writeln!(
        out,
        "{:>5}  {}  {:>4}  {:>5}  {:>9}  {:>3}  {:>3}  {:>5}  {:>5}  {:>6}  {:>10}",
        cell.key.arfcn,
        cell.channel.frequency,
        cell.key.bsic,
        or_dash(cell.level.map(|level| format!("{:.1}", level.dbfs))),
        // Adding 0 turns -0 into 0.
        cell.offset_hz.round() + 0.0,
        or_dash(area.map(|a| a.mcc)),
        or_dash(area.map(|a| a.mnc)),
        or_dash(area.map(|a| a.lac)),
        or_dash(cell.cell_identity()),
        format!("{}/{}", quality.blocks_decoded, quality.blocks),
        or_dash(neighbours),
    )
}

/// Writes everything as an indented JSON object.
pub(crate) fn json(report: &Report, out: &mut impl Write) -> io::Result<()> {
    serde_json::to_writer_pretty(&mut *out, report)?;
    writeln!(out)
}

/// The columns of [`csv`], described in `docs/output-formats.md`.
const COLUMNS: &str = "schema_version,band,arfcn,frequency_hz,bsic,index,level_dbfs,\
    above_floor_db,offset_hz,fit,mcc,mnc,lac,ci,sync_bursts,blocks,blocks_decoded,\
    neighbours,neighbours_complete";

/// Writes one line per cell. What is not known is empty.
pub(crate) fn csv(report: &Report, out: &mut impl Write) -> io::Result<()> {
    writeln!(out, "{COLUMNS}")?;
    for cell in &report.cells {
        writeln!(out, "{}", csv_fields(cell).join(","))?;
    }
    Ok(())
}

/// Numbers and identifiers, so that nothing ever needs quotes.
fn csv_fields(cell: &Cell) -> [String; 19] {
    let area = cell.location_area;
    let neighbours = cell.neighbours.as_ref();
    [
        SCHEMA_VERSION.to_string(),
        cell.band.id().to_owned(),
        cell.arfcn.to_string(),
        cell.frequency_hz.to_string(),
        cell.bsic.to_string(),
        cell.index.to_string(),
        or_empty(cell.level_dbfs),
        or_empty(cell.above_floor_db),
        cell.offset_hz.to_string(),
        cell.fit.to_string(),
        or_empty(area.map(|a| a.mcc)),
        or_empty(area.map(|a| a.mnc)),
        or_empty(area.map(|a| a.lac)),
        or_empty(cell.cell_identity),
        cell.quality.sync_bursts.to_string(),
        cell.quality.blocks.to_string(),
        cell.quality.blocks_decoded.to_string(),
        or_empty(neighbours.map(|list| {
            let arfcns: Vec<_> = list.arfcns.iter().map(ToString::to_string).collect();
            arfcns.join(" ")
        })),
        or_empty(neighbours.map(|list| list.complete)),
    ]
}

fn or_empty(value: Option<impl Display>) -> String {
    value.map_or_else(String::new, |value| value.to_string())
}

fn or_dash(value: Option<impl Display>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}
