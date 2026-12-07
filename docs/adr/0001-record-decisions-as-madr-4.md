---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois, "implementing coding agent, for the xtask and its libraries, under martinfrancois's instruction to decide alone what is easy to change"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Record decisions as MADR 4 records with an automated shape check

## Context and Problem Statement

seizurecheck gives a pass or fail against published standards, and much of its behaviour will rest on
choices the code can't explain: which reading of a vague rule was taken, which measurement settled
a threshold, which library was rejected. Most of the code will be written by coding agents in
sessions whose conversations are gone afterwards. martinfrancois asked that someone on a different
machine can maintain the project, understand the intent behind the decisions, and trace them. In
what shape should the repository record its decisions, so that the reasoning outlives the session
that produced it?

## Decision Drivers

* A maintainer or agent must find the reasoning without the conversation that produced it.
* The options that lost and the facts that decided a choice are the parts nobody can rebuild from
  the code later.
* martinfrancois's other repositories already use MADR with the same rules for agents, so the habit
  carries over.
* A check must be able to verify the shape, so that a record can't decay into a free-form note.
* The check must run with the repository's own toolchain, which is Rust and Cargo.

## Considered Options

* MADR 4 records under `docs/adr/`, checked by a Rust xtask
* Nygard-style records
* Free-form notes
* Rationale in code comments and `AGENTS.md` only

## Decision Outcome

Chosen option: "MADR 4 records under `docs/adr/`, checked by a Rust xtask", because it is the only
option with a fixed place for the rejected options and for how to confirm a decision, it matches
martinfrancois's other repositories, and its shape is regular enough for a program to check.

### Consequences

* Good, because every record names the options that lost and why, which stops the next person
  from trying them again.
* Good, because `cargo xtask check-adr` fails the build on a record that lacks a section, leaves
  one empty, keeps a template placeholder, picks an option it did not list, uses a status other
  than the two allowed ones, or cites an issue as a bare number.
* Good, because an accepted record is never rewritten to mean something else. A later record
  supersedes it, so the history of the reasoning stays readable.
* Bad, because a small decision costs a full record with front matter and a subsection per option.
  `docs/agents/specification-and-decision-records.md` says when that cost is owed.
* Bad, because the checker is code to maintain: about 580 lines plus tests in `xtask/src/adr.rs`,
  and three crates that only it uses.

### Confirmation

`ci/check.sh` runs `cargo xtask check-adr`, which checks every Markdown file in `docs/adr/` except
`adr-template.md`. `cargo test -p xtask` runs the checker's own tests, one per rule.
`docs/agents/specification-and-decision-records.md` lists when a record is required and how to
write one.

## Pros and Cons of the Options

### MADR 4 records under `docs/adr/`, checked by a Rust xtask

One Markdown file per decision, named `NNNN-short-title.md`, copied from `docs/adr/adr-template.md`:
YAML front matter with `status`, `date`, `decision-makers`, `consulted` and `informed`, then the
fixed MADR headings. A small Rust program in the workspace, run as `cargo xtask check-adr`, parses
every record and reports what departs from the shape.

* Good, because the shape asks for rejected options, consequences and a confirmation step.
* Good, because the same template, status rules and link style are in use in martinfrancois's other
  repositories.
* Good, because the check needs nothing beyond Cargo, which every contributor has.
* Bad, because the format is long for a one-line decision.

### Nygard-style records

One file per decision with four sections, Context, Decision, Status and Consequences, as Michael
Nygard first described them.

* Good, because the format is short and widely known.
* Bad, because it has no section for the options that lost, the part this project needs most.
* Bad, because it differs from martinfrancois's other repositories, so their rules would not carry
  over.

### Free-form notes

Each record is a title and a few paragraphs in whatever shape its author chose.

* Good, because a record costs almost nothing to write.
* Bad, because nothing makes the author list rejected options or say how to confirm the decision.
* Bad, because a program can't check a shape the files don't have.

### Rationale in code comments and `AGENTS.md` only

The reason for each choice is written next to the code or into `AGENTS.md`, with no separate
records.

* Good, because the reason sits where it applies.
* Bad, because `AGENTS.md` is read at the start of every agent session, so every rejected option
  would cost context on every run.
* Bad, because comments must stay short and describe the current code, which leaves no room for
  alternatives, measurements or a superseded decision.

## More Information

Where the decision comes from: martinfrancois asked on 2026-11-13 (18:20 UTC in the planning
interview) for OpenSpec "with ADRs", kept up to date through `AGENTS.md` guidance as in his other
projects. The MADR conventions themselves (the two status values, superseding instead of rewriting,
how `decision-makers` is filled, the link style) are his standing rules from those projects and were
not discussed in the interview. Where the checker lives and which libraries it uses were chosen by
the implementing coding agent, under martinfrancois's instruction from the same interview to decide
alone what is easy to change and to report it afterwards.

The format is described at [MADR](https://adr.github.io/madr/). The template is adapted from the
MADR 4.0.0 template: sections that MADR marks optional and this project requires are no longer
marked optional, and the placeholders state the project's conventions.

The checker lives in the `xtask` crate so that its dependencies stay out of the crates seizurecheck
ships. Two other homes were weighed. A Rust integration test would run the check only as part of
`cargo test` and print a list of problems as one failed assertion. A Python or Node script would
add a second toolchain to a Rust repository.

The checker reads Markdown with `pulldown-cmark` 0.13.6 and YAML with `yaml-rust2` 0.13.0 and
matches patterns with `regex` 1.13.1, because the project prefers an established library to
hand-written parsing. For YAML, `serde_yaml` was ruled out because its author archived it in 2024.
`saphyr` 0.3.4 and `serde-saphyr` 2.1.1 are maintained too, but on 2026-11-13 both had a release
less than seven days old, and `serde-saphyr` would add `serde` for five keys. `yaml-rust2` 0.13.0
was published on 2026-09-11.
