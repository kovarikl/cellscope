# Handoff: starting M6 (scanner application layer)

Use this once the M5 pull request is merged and the owner has approved
starting M6. Paste the prompt below into a fresh session in the repository
root.

## Prompt

```text
You are continuing development of Cellscope, a passive, receive-only Rust GSM
cell scanner. Start milestone M6 (scanner application layer): one library call
that scans a band and reports its cells. I approve starting M6.

1. Read AGENTS.md, docs/development/project-state.md, the M6 section of
   docs/development/roadmap.md and docs/development/handoff-m6.md (context
   below the prompt). Then read docs/architecture/{overview,data-flow,concurrency,
   frontend-integration}.md, ADRs 0005 and 0007, and docs/testing/strategy.md.
2. Check that main contains M5 (crates/cellscope-gsm/src/l2.rs exists); if not,
   stop and tell me. Create a branch from main. Run scripts/check.sh first.
3. Settle the open technical questions in project-state with measurements or ask
   me. Record decisions as ADRs.
4. Build in small tested steps: aggregation of blocks into cell observations
   first (pure, without threads), then configuration and plan, then threads,
   queues, events and cancellation.
5. Test with MockSource and synthetic signals: cancellation latency, slow
   consumers, lost samples, a panicking worker. Compare a scan of the local
   recordings with the results of M3 to M5.
6. Keep scope: broadcast channels only. No CLI work beyond examples (M7).
7. Finish with the milestone-validate skill, scripts/check.sh green, docs and
   project-state updated, and a report separating verified, unverified, planned
   and hardware-dependent items. Do not start M7.

Privacy: the GitHub repository is public. Never commit channels together with
their BSICs, or anything from BCCH blocks that identifies a cell. Keep such data
in fixtures/local/. Before any push, scan every commit for such data, not only
the final files.

Work autonomously, commit in small steps on your branch, and ask me before
pushing or publishing anything.
```

## Context the next session needs

**Interface from M5.** `gsm::l2::BbisFrame::parse(&octets)` splits a block of
`gsm::bcch::receive`; `gsm::rr::SystemInformation::parse(frame.message)` gives one of
the types 1, 2, 2bis, 2ter, 3, 4 or `Other` with the message type. Errors are
normal input: count them, do not stop.

**Identity.** Type 3 alone has the cell identity; types 3 and 4 have the location
area. The BSIC comes from the SCH. An MNC keeps its number of digits: 01 and 001
are different networks.

**Neighbours.** The list is spread over types 2, 2bis and 2ter. `partial` (EXT-IND)
says that type 2 is not the whole list. Combine only parts with the same `ba_ind`;
read TS 44.018 §10.5.2.22 and §10.5.2.22a before merging.

**Time per carrier.** 1.9 s for a full cycle of messages, up to 7.5 s for type 2ter if
a cell also sends 2bis ([data flow](../architecture/data-flow.md)). The recordings
of 1 s hold only about half a cycle, so a type may be missing there.

**Two cells on one channel** occur in the recordings. Keep them apart by BSIC and
timing (`gsm::sync::cells`).

**Committable expected results.** A scan result of real recordings identifies cells.
Commit only results for synthetic signals; invented messages with country code 001
are in `fixtures/golden/system-information-wireshark.txt`.
