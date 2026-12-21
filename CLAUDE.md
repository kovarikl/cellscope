# CLAUDE.md

The repository instructions live in AGENTS.md and are imported here, so there
is a single source of truth:

@AGENTS.md

## Claude Code specifics

- Repository skills in `.claude/skills/`: `standards-feature` (implement a
  spec-derived feature), `dsp-review` (review numerical/DSP code),
  `milestone-validate` (check a milestone against its acceptance criteria,
  including an architecture review). Use them for those tasks.
- Spec text: after `scripts/fetch-standards.sh`, the PDFs are in
  `docs/standards/local/`. The Read tool can read them page by page (e.g.
  `pages: "17-18"`). Optional text copies for grepping:
  `scripts/extract-standards-text.py` (needs `pypdf`), output in
  `docs/standards/local/text/`.
- Use the task list for multi-step work, and run `scripts/check.sh` before
  reporting a task as complete.
- Do not push, publish crates, open PRs or create remote resources unless the
  owner asks in the current conversation.
- `crates/cellscope-gsm/CLAUDE.md` imports that crate's scoped rules; read
  them before touching GSM code.
