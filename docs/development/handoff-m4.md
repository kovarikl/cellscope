# Handoff: starting M4 (broadcast channel decoding)

Use this once the M3 pull request is merged and the owner has approved
starting M4. Paste the prompt below into a fresh session in the repository
root.

## Prompt

```text
You are continuing development of Cellscope, a passive, receive-only Rust GSM
cell scanner. Start milestone M4 (broadcast channel decoding): decode BCCH
blocks with error detection. I approve starting M4.

1. Read AGENTS.md, crates/cellscope-gsm/AGENTS.md,
   docs/development/project-state.md, the M4 section of
   docs/development/roadmap.md and docs/development/handoff-m4.md (context
   below the prompt). Then read docs/development/dsp-guidelines.md,
   docs/testing/{strategy,validation}.md and the rows GSM-PHY-006, GSM-COD-002
   and -003 of docs/standards/traceability.md with their clauses.
2. Check that main contains M3 (crates/cellscope-gsm/src/sync.rs exists); if
   not, stop and tell me. Create a branch from main. Run scripts/check.sh first.
3. Use the standards-feature skill. Build in this order, each step tested:
   normal burst demodulation with the training sequence given by the BCC,
   BCCH positions in the 51-multiframe, de-interleaving, convolutional
   decoding, Fire code check.
4. Validate against blocks that our own encoder did not produce, and on
   recordings byte for byte against an independent decoder. Record only
   observed results.
5. Keep scope: BCCH only. Never decode or store paging or access grant
   contents, dedicated channels or traffic. No message parsing (M5).
6. Review with the dsp-review and milestone-validate skills. Finish with
   scripts/check.sh green, docs, traceability and project-state updated, and a
   report separating verified, unverified, planned and hardware-dependent
   items. Do not start M5.

Work autonomously, commit in small steps on your branch, and ask me before
pushing or publishing anything.
```

## Context the next session needs

**Interfaces from M3.** `gsm::phy::ChannelSelector` gives baseband at four
samples per symbol. `gsm::sync::synchronise` gives each decoded SCH burst with
frame number, start position (to a fraction of a sample) and frequency offset;
`same_cell` groups them. Frame `n` later starts 5000 samples later.

**Reusable parts.** `phy::sch` holds a least-squares channel estimate and a
max-log MAP equaliser for any known bits. They are written for the
synchronisation burst; a normal burst has 26 training bits instead of 64, so
the search window and the number of taps need another look. The convolutional
code is the same (TS 45.003 §4.7 refers to TCH/FS); check §4.1.3 for its use on
the BCCH.

**Test generator.** `crates/cellscope-gsm/tests/support` sends random bits in
the BCCH frames; it needs normal bursts with training sequences.

**Real input.** One second holds four BCCH blocks per cell. The decoded cells,
with their strength, are listed in `fixtures/local/m3-evidence/`.
Channels with their BSICs, and everything in BCCH blocks that identifies a
cell, reveal where a recording was made: keep them out of Git, and ask the
owner before committing vectors from recordings.

**Independent decoder.** gr-gsm runs in a container (command in
`docs/testing/validation.md`); `scripts/check-sch-with-grgsm.py` shows how to
take its output. It needs strong carriers. Its BCCH mode also decodes paging and access grant blocks: keep only frames 2 to 5
of 51 and drop the rest unseen.

**Traps.** One channel in the recordings carries two cells. A capture that starts
between FCCH and SCH loses that SCH burst. Bit order: bit m of
octet n is d(8(n-1) + m-1), TS 44.004 §7.10 (traceability, note 1).
