# Contributing

Thanks for your interest. Cellscope is licensed under the [MIT License](LICENSE);
contributions are accepted under the same license. The rules below apply to
everyone, including coding agents.

## Ground rules

- Read [AGENTS.md](AGENTS.md): scope boundaries, architecture rules,
  standards-first policy and the definition of done apply to all changes.
- Passive and receive-only. Changes that add transmission, subscriber
  identification, interception of private traffic or cryptanalysis will not
  be accepted.
- Do not copy code from GPL projects (gr-gsm, Osmocom, …). Cite specs by
  number, version and clause instead.

## Reporting problems

Open an [issue](https://github.com/kovarikl/cellscope/issues) for bugs, ideas
and questions. Report vulnerabilities privately ([SECURITY.md](SECURITY.md)).
Issues are public: never post recordings, decoded broadcast blocks, or
channels together with the identity codes received on them.

For larger changes, open an issue before you write code, so that scope and
design can be settled first.

## Workflow

Fork the repository, work on a branch and open a pull request against `main`.
Pull requests are squash-merged.

1. Check [project-state](docs/development/project-state.md) and the
   [roadmap](docs/development/roadmap.md) for the active milestone.
2. Keep changes small and testable. Add tests with the code; for
   standards-derived logic, add independent vectors and their provenance to
   [docs/testing/validation.md](docs/testing/validation.md) and rows to
   [docs/standards/traceability.md](docs/standards/traceability.md).
3. Run `scripts/check.sh`. It must pass.
4. Significant decisions get an ADR in `docs/adr/`.
5. Update project-state.

## Commit messages

Imperative subject line ≤ 72 characters, e.g. `gsm: add SCH parity check`.
Prefix with the crate or area (`core`, `sdr`, `gsm`, `cli`, `docs`, `ci`).

## Large files

Never commit IQ recordings or specification PDFs. See
[docs/testing/fixtures.md](docs/testing/fixtures.md).
