---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Specify behaviour with OpenSpec changes that include a decision review step

Narrowed by [ADR 0353](0353-the-generated-openspec-skills-are-removed.md): the generated skills
are removed, and contributors install them for themselves if they want them. Narrowed by
[ADR 0542](0542-the-npm-packages-of-the-ci-image-are-locked-and-the-release-build-has-none.md):
`ci/npm/` pins OpenSpec in place of `mise.toml`.

## Context and Problem Statement

seizurecheck's value is that its verdicts can be traced: each one to a requirement, each requirement
to a clause of a standard or to a named interpretation. Coding agents will write most of the code,
and an agent builds what the text in front of it says. The project therefore needs a place where
behaviour is written down before it is built, a way to change that text in reviewable steps, and a
point in each step where the question "did we just decide something lasting?" is asked. How should
the repository specify behaviour and tie each change to the decision records?

## Decision Drivers

* Each rule of a standard must be a requirement that cites its clause, in one known place.
* Specs must match the code on `main` at every commit.
* Decisions must be captured while the change is made. Asking afterwards has not worked reliably.
* The workflow must work for Claude Code and Codex, and for a person without either.
* Every machine must run the same version of the tool, with usage statistics off.
* martinfrancois already has skills for interviewing, test-first work and review, and does not want
  a second set.

## Considered Options

* OpenSpec 2.0.0 with a project schema that adds an `adr` step
* The intent-driven template as published
* OpenSpec 2.0.0 with a rule in `AGENTS.md` only
* One hand-maintained specification file

## Decision Outcome

Chosen option: "OpenSpec 2.0.0 with a project schema that adds an `adr` step", because it keeps
OpenSpec's delta-and-archive workflow and its strict validation, and makes the decision review a
step no change can skip, without taking on another project's skills and folder layout.

### Consequences

* Good, because every change in behaviour leaves a proposal, a requirement delta, a design, a
  decision review and a task list in `openspec/changes/archive/`, and the merged requirements in
  `openspec/specs/`.
* Good, because `openspec validate --all --strict` runs in `ci/check.sh`, so a malformed spec or
  change fails the build.
* Good, because `tasks` requires `adr`: an agent that follows the workflow can't start
  implementing before it has answered the decision question.
* Bad, because the schema is a fork. OpenSpec updates do not reach it, so each update needs a
  comparison by hand. The Renovate rule for OpenSpec carries the steps, and
  `docs/agents/dependencies.md` repeats them.
* Bad, because OpenSpec checks only that `adr.md` exists. Whether the review was honest is for the
  pull request review to judge.
* Bad, because OpenSpec 2.0.0 was two days old when it was adopted, against the project's own
  seven-day wait. martinfrancois made that exception once, for this release, because it is easier to
  get started on version 2 (his reason, paraphrased). Later OpenSpec releases wait like
  everything else.
* Neutral, because the generated skills for Claude Code are symbolic links into `.agents/skills/`.
  A Windows checkout without symbolic link support sees them as small text files, and Claude Code
  there finds no OpenSpec skills. The `openspec` commands still work.

### Confirmation

`openspec/config.yaml` names the schema `seizurecheck`. `openspec schema validate seizurecheck` passes.
`openspec status --change <name>` on any new change lists five artifacts with `adr` between
`design` and `tasks`. `mise.toml` pins `npm:@fission-ai/openspec` to an exact version and sets
`OPENSPEC_TELEMETRY=0`, as do `ci/Containerfile` and `ci/check.sh`.

## Pros and Cons of the Options

### OpenSpec 2.0.0 with a project schema that adds an `adr` step

The built-in `spec-driven` schema, copied into `openspec/schemas/seizurecheck/` with
`openspec schema fork spec-driven seizurecheck`, plus one artifact: `adr.md`, written after `design.md`
and required by `tasks.md`. Its instruction, in the project's own words, makes every change answer
whether it makes a lasting decision, turns each such decision into a MADR 4 record under
`docs/adr/`, and has accepted records superseded instead of rewritten.

* Good, because the decision review happens at the moment the design choices are fresh.
* Good, because records stay in `docs/adr/` in the shape
  [ADR 0001](0001-record-decisions-as-madr-4.md) sets, checked by the same program.
* Good, because `openspec/config.yaml` gives every artifact the project's constraints: the
  glossary, the determinism rules, what must never be committed, and test-first.
* Bad, because a forked schema must be compared with upstream by hand after each update.

### The intent-driven template as published

The [intent-driven template](https://github.com/intent-driven-dev/intent-driven-template), MIT
licensed, which is where the idea of an `adr` step comes from. Adopting it would mean porting it
to OpenSpec 2 and to Claude Code and Codex.

* Good, because it exists and has users: 199 stars on 2026-11-13.
* Bad, because it targets OpenCode and the commands of OpenSpec 1.x.
* Bad, because it bundles about ten skills and four sub-agents that duplicate what martinfrancois
  already has.
* Bad, because it had one author, 35 commits and no release, so a port would be ours to maintain
  anyway.
* Bad, because it writes records to `adr/` in a short form without rejected options, and forbids
  any edit to an accepted record, including the status line that marks it superseded and the
  correction of a wrong link.

### OpenSpec 2.0.0 with a rule in `AGENTS.md` only

OpenSpec as installed, with the artifacts proposal, specs, design and tasks, and a rule in
`AGENTS.md` that asks for decision records.

* Good, because there is nothing to maintain beyond a version number.
* Bad, because the decision question is a rule to remember, with no artifact to show it was
  asked. OpenSpec 2 writes nothing into `AGENTS.md` itself, so the rule would stand alone.

### One hand-maintained specification file

A single `SPEC.md` edited directly in each pull request, as one of martinfrancois's other projects
does. martinfrancois asked for OpenSpec instead, so this option was not put to him.

* Good, because the whole contract is one file to read.
* Bad, because six standards with dozens of requirements each make one very long file, and
  nothing checks its structure.
* Bad, because a change is only a diff: the proposal, the design and the decision review have no
  home.

## More Information

Where the decision comes from: the planning interview of 2026-11-13 (times in UTC). martinfrancois
asked for OpenSpec with decision records at 18:20, having not used OpenSpec before, and accepted the
proposed setup at 18:22. At 18:23 he chose version 2.0.0 although it "breaks our 7 day rule"; under
that rule the release would have become eligible on 2026-11-18. At 18:28 he asked whether to use
the intent-driven template. Of the three options then put to him (the project schema, the
template, and a rule in `AGENTS.md` only) he picked the first at 18:30.

A change's `design.md` moves into the archive with the change, where nobody looks for the reason
behind a line of code. That is why lasting decisions go to `docs/adr/` and `adr.md` only lists
them.

OpenSpec is at [Fission-AI/OpenSpec](https://github.com/Fission-AI/OpenSpec), MIT licensed.
Version 2.0.0 was released on 2026-11-11 and adopted on 2026-11-13. `openspec init --tools
claude,codex` generated the skills, with the default `core` profile.

The commands a contributor uses are in `docs/agents/specification-and-decision-records.md`. A
machine without mise can run the pinned version with `pnpm dlx` or through `ci/run openspec`.
