---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# OpenSpec 2.3.0 is adopted before its seven-day wait

## Context and Problem Statement

The repository pinned OpenSpec 2.0.0 in `mise.toml`
([ADR 0002](0002-openspec-changes-with-a-decision-review-step.md)). Four releases followed:
2.1.0 on 2026-11-17, 2.1.1 on 2026-11-19, 2.2.0 on 2026-11-24 and 2.3.0 on 2026-12-02 (UTC).
[ADR 0296](0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md) keeps the
rule that a release is used only once it is seven days old, so 2.3.0 would be due on 2026-12-09.
Renovate has not run on this repository, so no pull request proposed any of the four.

2.0.0 bundles `cross-spawn` 7.0.6. Advisory GHSA-ghv9-86vm-4v8m, published 2026-12-01 and rated
critical, covers `cross-spawn` from 7.0.0 to before 7.1.0: command injection on Windows when it
spawns a batch file. 2.3.0 bundles 7.1.2. The advisory affects Windows only; CI runs the OpenSpec
checks on Linux.

A review of how the repository uses OpenSpec on 2026-12-07 asked to move to 2.3.0. Should it wait
until 2026-12-09?

## Decision Drivers

* The seven-day wait protects against a bad release that other users find and that gets pulled.
* A contributor on Windows who runs `mise install` gets the vulnerable `cross-spawn` with 2.0.0.
* The project's schema is a fork of the built-in `spec-driven` schema and must keep validating.
* The update should land before other OpenSpec changes build on 2.0.0.

## Considered Options

* Adopt 2.3.0 now, as a one-time exception martinfrancois allowed
* Wait until 2.3.0 is seven days old

## Decision Outcome

Chosen option: "Adopt 2.3.0 now, as a one-time exception martinfrancois allowed", because
martinfrancois decided on 2026-12-07 to take 2.3.0 before its seventh day. The security rule of
`docs/agents/dependencies.md` would allow the `cross-spawn` fix at once, but 2.3.0 also brings new
features released five days earlier, which the rule does not cover; martinfrancois's exception is
what allows those. 2.1.0, 2.1.1 and 2.2.0 were already more than seven days old. The checks below
found nothing in the project that has to change.

Checked on `main` (ec03c36) with 2.3.0:

* `openspec schema fork spec-driven upstream-check` gives a schema that differs from the built-in
  `spec-driven` of 2.0.0 only in its name, so the fork in `openspec/schemas/seizurecheck/` needs
  no change.
* `openspec validate --all --strict --no-interactive` passes the 17 specs, and
  `openspec schema validate seizurecheck` reports the schema valid.
* `openspec update` regenerated the six skills and added the `openspec` router skill of 2.2.0.

Narrows [ADR 0296](0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md)
for this one release. Later OpenSpec releases wait seven days like everything else, unless an
advisory makes them a security fix.

### Consequences

* Good, because the repository no longer hands Windows contributors a `cross-spawn` with a
  critical advisory.
* Good, because `openspec archive` stops before it touches `openspec/specs/` when the archive
  folder already exists (2.1.1), and `validate <change> --strict` warns when a MODIFIED
  requirement grows past 500 characters against its main-spec baseline (2.1.1).
* Bad, because a fault in 2.3.0 that other users find in its first week would reach this
  repository first.
* Neutral, because 2.3.0 puts the deterministic spec merge of `openspec archive` into maintenance
  mode: bugs are still fixed and existing workflows need no change, but no new merge features
  come.

### Confirmation

When this was adopted, `mise.toml` pinned `"npm:@fission-ai/openspec" = "2.3.0"` and
`ci/run openspec --version` printed `2.3.0`. Renovate has raised the pin since then,
and `ci/check.sh` passes `openspec validate --all --strict --no-interactive`.

## Pros and Cons of the Options

### Adopt 2.3.0 now, as a one-time exception martinfrancois allowed

Raise the pin to 2.3.0 on 2026-12-07, five days after its release, regenerate the skills and
compare the schema as `docs/agents/dependencies.md` says.

* Good, because it fixes the `cross-spawn` advisory at once.
* Good, because the next OpenSpec changes are written with the version the project keeps.
* Bad, because it skips two of the seven days.

### Wait until 2.3.0 is seven days old

Keep 2.0.0 until 2026-12-09 and update then.

* Good, because it keeps the rule without an exception.
* Bad, because Windows contributors keep the vulnerable `cross-spawn` for two more days, and
  changes written in between use 2.0.0.

## More Information

The release notes are in OpenSpec's `CHANGELOG.md` at
[github.com/Fission-AI/OpenSpec](https://github.com/Fission-AI/OpenSpec/blob/main/CHANGELOG.md).
The earlier exception for OpenSpec 2.0.0 is in ADR 0002. Look at this record again when
OpenSpec's archive merge changes, which its maintainers discuss in
[OpenSpec issue 2033, on the future of the archive merge](https://github.com/Fission-AI/OpenSpec/issues/2033).
