---
name: milestone-validate
description: Check whether a Cellscope roadmap milestone is really complete - run validation, check each acceptance criterion against evidence, review architecture boundaries and documentation, and update project state honestly. Use at the end of a milestone or when asked for a milestone or architecture review.
---

# Milestone validation and architecture review

1. Read the milestone in `docs/development/roadmap.md` and
   `docs/development/project-state.md`.
2. Run `scripts/check.sh` and record the actual output (pass/fail per step).
3. For **each acceptance criterion**, find the evidence: a test name, a
   command output, a document, or an owner-run hardware observation. Mark it
   met / not met / not verifiable here. Never mark a hardware criterion as
   met without a recorded observation from the owner.
4. **Architecture review:**
   - `cargo deny check bans` passes and `deny.toml` has `wrappers` entries
     for every internal crate that exists.
   - `cargo tree -e normal -p <crate>` for each library crate: no frontend
     crates, no async runtime, no GUI framework, no backend in
     core/sdr/dsp/gsm/scanner.
   - No `unsafe` outside backend crates; every `unsafe` block has `SAFETY:`.
   - Public API documented; no reusable logic in the CLI.
   - New dependencies recorded in `docs/development/dependencies.md`.
5. **Standards review:** every new spec-derived item has a traceability row
   and, if it claims `validated`, a vector set in
   `docs/testing/validation.md`.
6. **Docs:** architecture docs and ADR statuses match the code.
7. Update project-state: completed work, failures, unverified items, next
   task. Report the gaps plainly; do not weaken criteria.
