# AI contribution policy

AI-assisted contributions are welcome when they are transparent, reviewable and owned by a
person. Most of seizurecheck was written by coding agents, so the rules they follow are the ones in
[AGENTS.md](AGENTS.md) and [docs/agents/](docs/agents/).

## Expectations

- A person is responsible for the design, code, tests, docs, licensing and security of every
  submitted change.
- Disclose material AI help in the pull request. Completion, search, formatting or typo fixes
  need no detailed disclosure. When AI helped, name the harness (app, CLI or extension)
  and model. For multiple models, say what each did, including subagent work and review.
  Write "unknown" if the tool does not show the model.
- Review generated changes before you commit them. Don't submit a change you can't explain or
  maintain.
- Run the checks yourself and give the commands and their results in the pull request.
- Don't paste tokens, private repository links, local paths of your machine or other private
  data into AI tools for a contribution here.
- Don't let a tool add a standards text, an extract of one, or a video or image whose licence is
  not open and stated. [What must never be committed](docs/agents/never-commit.md) says why.
- Keep generated pull requests focused. Separate a broad rewrite from a change in behaviour.

## Maintainer review

AI-assisted changes are reviewed like any other change. Disclosure doesn't replace tests,
records or careful review.
