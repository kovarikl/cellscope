# Output of `cellscope scan` and `cellscope replay`

`--format table` (default), `json` or `csv`. The result goes to stdout, progress and
warnings to stderr. The types are in `cellscope_scanner::export`, the reasons in
[ADR 0012](adr/0012-export-format.md).

**A list of received cells shows where it was received.** Think before you publish
one. All examples in this repository are invented.

## Example

`fixtures/synthetic/two-cells` is a recording of two invented cells
([fixtures](testing/fixtures.md)):

```console
$ cargo run -q -p cellscope-cli -- replay fixtures/synthetic/two-cells 2>/dev/null
ARFCN  DOWNLINK     BSIC   dBFS  OFFSET Hz  MCC  MNC    LAC     CI  BLOCKS  NEIGHBOURS
    1  935.200 MHz    10  -13.6        404  001   00  40501  57457     2/2           2
    4  935.800 MHz    53  -19.5       -251  001  011  27513  21158     2/2          1+
```

The same as [JSON](../fixtures/synthetic/two-cells.expected.json) and
[CSV](../fixtures/synthetic/two-cells.expected.csv).

In the table, `-` means not known, and a `+` that the list of neighbours is known to
be incomplete. The table is for people: its layout can change at any time. Programs
should read JSON or CSV.

## Schema version

JSON has the member `schema_version`, CSV a column of that name. This page describes
version **1**. The version increases when a field is removed or renamed, or changes
its meaning. **New fields can appear without a new version**, so ignore what you do
not know, and find CSV columns by their name.

## Cells

One object of `cells` in JSON, one line in CSV, by ascending frequency.

| JSON | CSV | Meaning |
|---|---|---|
| `band` | `band` | Band scanned, as named by `cellscope bands`, e.g. `egsm900` |
| `arfcn` | `arfcn` | Channel of the BCCH carrier |
| `frequency_hz` | `frequency_hz` | Nominal downlink frequency of the channel |
| `bsic` | `bsic` | Base station identity code, 0 to 63 (decimal, not the octal NCC and BCC) |
| `index` | `index` | Tells cells with the same channel and BSIC apart; almost always 0 |
| `level_dbfs` | `level_dbfs` | Level of the channel relative to full scale, dB. **Not calibrated**: comparable within one scan with a fixed gain only |
| `above_floor_db` | `above_floor_db` | Level above the noise floor around the channel, dB |
| `offset_hz` | `offset_hz` | Distance from the nominal frequency. Mostly the error of the receiver |
| `fit` | `fit` | How well the bursts fit the model of the channel, 0 to 1 |
| `quality.sync_bursts` | `sync_bursts` | Synchronisation bursts decoded |
| `quality.blocks` | `blocks` | BCCH blocks received completely |
| `quality.blocks_decoded` | `blocks_decoded` | Those that passed the error check |
| `quality.receptions`, `quality.messages_rejected` | | Captures with this cell; messages that could not be parsed |
| `location_area.mcc`, `.mnc`, `.lac` | `mcc`, `mnc`, `lac` | Country, network, location area. MCC and MNC are strings: `01` and `001` are different networks |
| `cell_identity` | `ci` | Cell identity |
| `neighbours.arfcns` | `neighbours` | Channels of neighbour cells; in CSV separated by spaces |
| `neighbours.complete` | `neighbours_complete` | `false`: parts of the list are known to be missing. `true` is no guarantee ([limitations](development/project-state.md#known-limitations)) |
| `first_seen_s`, `last_seen_s` | | Seconds since the start of the scan |
| `messages` | | The latest System Information of types 1, 2, 2bis, 2ter, 3 and 4, with all fields of TS 44.018 that Cellscope parses |

What was not received is `null` in JSON and empty in CSV. A cell without any decoded
block has only the first ten columns and the counts.

One decoded burst is weak evidence: about one undecodable burst in 2000 passes the
check by chance. Look at `sync_bursts` and `blocks_decoded` before believing a cell.

CSV has no quotes, because no value needs them. Spreadsheets drop the leading zeros
of `mcc` and `mnc` unless you import these columns as text.

## The rest of the JSON document

| Member | Meaning |
|---|---|
| `status` | `completed`; `cancelled` (Ctrl-C); `failed`. In the last two cases the cells found so far are there |
| `error` | Why it failed |
| `started` | UTC, ISO 8601. `null` for recordings |
| `duration_s` | Seconds. `null` for recordings |
| `bands` | Bands that were to be scanned |
| `candidates` | Channels that stood out in the survey: `band`, `arfcn`, `frequency_hz`, `level_dbfs`, `above_floor_db`, `shape` |
| `untunable` | Channels that could not be received, by band. **Nothing is known about cells there** |
| `statistics` | `captures`, `samples`, `breaks`, `lost_samples`, `failed_hops`, `channels_decoded` |

For recordings, all that comes from a clock is `null`, `first_seen_s` and
`last_seen_s` included: when they were evaluated says nothing about the cells. The
same recordings therefore always give the same output.

## Exit status

| Status | Meaning |
|---|---|
| 0 | Done. Also if no cell was found |
| 1 | Failed. What was found before is still printed |
| 2 | Wrong usage |
| 130 | Ended by Ctrl-C or SIGTERM. What was found is printed. A second Ctrl-C ends the program at once, without output |
