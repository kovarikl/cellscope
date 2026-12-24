//! Results on stdout.

use std::fmt::Display;
use std::io::{self, Write};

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

fn or_dash(value: Option<impl Display>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}
