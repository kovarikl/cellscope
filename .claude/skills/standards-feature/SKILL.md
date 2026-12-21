---
name: standards-feature
description: Implement a Cellscope feature derived from a 3GPP/ETSI specification (GSM bands, bursts, channel coding, LAPDm, System Information parsing) with clause citations, independent test vectors and traceability updates. Use when adding or changing any standards-derived code in cellscope-gsm or related crates.
---

# Implement a standards-derived feature

1. **Locate the requirement.** Find the clause in the baseline
   (`docs/standards/register.md`). Ensure the PDFs exist
   (`scripts/fetch-standards.sh`). Read the clause from the PDF itself
   (Read tool with `pages`). Extracted text in `docs/standards/local/text/`
   is for searching only; it garbles equations and tables.
2. **Write down what the spec says.** Note exact constants, bit numbering
   and field order with clause and PDF page. If anything is ambiguous or
   missing, stop: record it as UNVERIFIED in project-state and ask the owner.
   Never fill gaps from memory or from other implementations' code.
3. **Plan independent validation first.** Decide where expected values come
   from: hand computation from the spec, a spec example, or an external tool
   run on shared input. Create a vector-set ID and add it to
   `docs/testing/validation.md` with provenance. A round trip through our own
   encoder and decoder does not count as validation.
4. **Add traceability rows** in `docs/standards/traceability.md`
   (status `planned` → `implemented` → `validated`).
5. **Implement** in the right module (`crates/cellscope-gsm/AGENTS.md`).
   Doc comments cite spec, version and clause. Typed errors for malformed
   input; no panics; explicit casts.
6. **Test**: golden vectors, boundaries, malformed input. Introduce one
   deliberate error in the transcribed data and confirm a test fails, then
   revert it.
7. **Validate** with `scripts/check.sh`.
8. **Report** what is verified, what is only internally consistent, and what
   is still unverified. Update project-state.
