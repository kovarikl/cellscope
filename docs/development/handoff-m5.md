# Handoff: starting M5 (GSM protocol layer)

Use this once the M4 pull request is merged and the owner has approved
starting M5. Paste the prompt below into a fresh session in the repository
root.

## Prompt

```text
You are continuing development of Cellscope, a passive, receive-only Rust GSM
cell scanner. Start milestone M5 (GSM protocol layer): turn BCCH blocks into
cell information. I approve starting M5.

1. Read AGENTS.md, crates/cellscope-gsm/AGENTS.md,
   docs/development/project-state.md, the M5 section of
   docs/development/roadmap.md and docs/development/handoff-m5.md (context
   below the prompt). Then read docs/testing/{strategy,validation}.md and the
   rows GSM-L2-*, GSM-RR-* and GSM-CN-* of docs/standards/traceability.md with
   their clauses.
2. Check that main contains M4 (crates/cellscope-gsm/src/bcch.rs exists); if
   not, stop and tell me. Create a branch from main. Run scripts/check.sh first.
3. Use the standards-feature skill. Build in this order, each step tested: Bbis
   framing with the length indicator, message type, LAI and cell identity,
   System Information 3 and 4, 1, 2, 2bis and 2ter, frequency lists.
4. Validate against messages decoded by an independent tool (Wireshark), and
   test malformed input. Record only observed results.
5. Keep scope: System Information on the BCCH only. Recognise other messages by
   type and skip them.
6. Finish with the milestone-validate skill, scripts/check.sh green, docs,
   traceability and project-state updated, and a report separating verified,
   unverified, planned and hardware-dependent items. Do not start M6.

Privacy: the GitHub repository is public. Never commit channels together with
their BSICs, or anything from BCCH blocks that identifies a cell. Keep such data
in fixtures/local/. Ask me before committing any test vector from a recording.
Before any push, scan every commit for such data, not only the final files.

Work autonomously, commit in small steps on your branch, and ask me before
pushing or publishing anything.
```

## Context the next session needs

**Interface from M4.** `gsm::sync::cells(&synchronise(&baseband))` gives the
synchronisation bursts of each cell; `gsm::bcch::receive(&baseband, &cell)` gives
its blocks: frame number and `Result<[u8; 23], FireCodeError>`. The octets are in
order, bit 1 is the least significant bit of each, as in the figures of TS 44.018.

**When messages are sent.** Frame number div 51 mod 8 (TC) decides which System
Information a block holds (TS 45.002 §6.3.1.3). A full cycle takes 1.9 s, so a
one-second recording holds only about half of it.

**Real input.** `fixtures/local/bcch-expected.txt` has 112 blocks (27 different)
that gr-gsm and Osmocom decoded, with recording, carrier, frame number and BSIC.
`cargo run --release -p cellscope-scanner --example synchronise -- -b <recording>`
prints Cellscope's own. Both identify cells: never commit them.

**Committable test messages.** Real System Information reveals the place even
without a channel (LAI, cell identity). Encode invented messages by hand from the
figures, or change a real one only after asking the owner.

**Not received.** BCCH Ext (frames 6 to 9 of 51), see project-state.
