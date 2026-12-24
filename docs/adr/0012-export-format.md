# 0012 — Export format

- Status: Accepted
- Date: 2026-12-24

## Context

ADR 0005 decided on an optional `serde` feature and a `schema_version`. M7 brought
the first export. Open were where the format is defined, what the version promises,
and how a replay can reproduce committed output exactly, as its acceptance criterion
demands, although floating point results differ in the last bits between platforms.

## Decision

1. **The documents are types of their own** in `cellscope_scanner::export`, not the
   `ScanResult` with derives. A change of the scanner then cannot change the format
   unnoticed, and units and rounding have a place. The messages in it are the types
   of `cellscope-gsm`, which follow the specification and change rarely.
2. **In the library, behind the feature `serde`.** A graphical frontend needs the
   same documents. Turning them into text (JSON, CSV) is up to the frontend.
3. **`Serialize` only.** Nothing reads the documents back. Derived `Deserialize`
   would also create values that the constructors reject, such as a BSIC of 200.
4. **The version increases when a field is removed or renamed, or changes its
   meaning.** Additions do not increase it.
5. **Values are rounded**: levels to 0.1 dB, offsets to 1 Hz, the fit to 0.01. That
   is finer than an uncalibrated receiver can tell, and hides the last bits.
6. **A replay contains nothing that was read from a clock.**

## Consequences

- Two sets of types have to be kept in step; the compiler and the committed expected
  output help.
- A value close to a rounding boundary can still differ between platforms. In the
  committed example, the closest is 0.004 dB away.
- Events are not serializable yet. The first frontend that needs them adds it.

## Alternatives considered

- **Derives on `ScanResult`**: less code, but every refactoring would be a change of
  the format, and `Duration` or `SystemTime` have awkward default forms.
- **The `csv` crate**: every field is a number or a plain identifier, so nothing
  needs quoting; joining with commas is enough.
- **One JSON object per line while scanning**: needed for continuous scans, which the
  command line does not offer yet.
