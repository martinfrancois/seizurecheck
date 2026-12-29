---
status: accepted
date: 2026-12-28
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# An identifier of a rule set names one edition and never moves to another

## Context and Problem Statement

[ADR 0523](0523-an-identifier-of-a-rule-set-names-the-document-and-the-rule.md) left the edition out of the
identifiers: `itu-r-bt1702` stood for the current edition of BT.1702. When BT.1702-4 came with other limits, the same
command would check against those after an update. Can a broadcaster be held to a certain edition, and does the
identifier have to name it then? And which editions run when nobody selects a rule set?

They can. Delivery rules and laws name editions:

* The [delivery page of Warner Bros. Discovery](https://partnerhub.warnermediagroup.com/ingest-specifications/sdr-content),
  release 2.8 of 23 September 2026, asks for content that follows ITU-R BT.1702-3. It rejects what doesn't.
* The [UK list of approved test devices](https://clearcast.co.uk/wp-content/uploads/2024/02/DPP-Supplement-PSE-Test-Devices-v3.4.1-1.pdf#page=3)
  took out the versions of tools that didn't comply with BT.1702-1, in its version 3.3 of 4 February 2019.
* The UK delivery rules DPP012 v2.0 accept a tool for BT.1702-2 or BT.1702-3, and Section 508 in the US points to
  WCAG 2.0 ([ADR 0010](0010-current-editions-only-one-wcag-choice.md)).

This record narrows ADR 0523 in what an identifier says about the edition, and in which names the message about an
unknown identifier recognises.

## Decision Drivers

* A user held to an edition by a contract or a law gets the verdict of that edition, also after an update.
* The same command checks against the same limits for as long as it works.
* Whoever reads a summary or a report sees which edition was checked.
* From version 1.0.0 on, an identifier can't change without a new major version.

## Considered Options

* The edition in every identifier, which never moves
* The current edition without its name, an older one with it
* The edition in the report only, with an option that demands one

## Decision Outcome

Chosen option: "The edition in every identifier, which never moves", because a user held to an edition can then name it,
and no update changes what a command checks.

| Version 0.7.1 | From version 1.0.0 | Short name |
| --- | --- | --- |
| `wcag-2-3-1` | `wcag-2-2-sc-2-3-1` | WCAG 2.2 SC 2.3.1 |
| `trace` | `trace-2024` | Trace 2024 proposal |
| `iso-9241-391` | `iso-9241-391-2016` | ISO 9241-391:2016 |
| `itu-r-bt1702` | `itu-r-bt1702-3` | ITU-R BT.1702-3 |
| `ofcom` | `ofcom-2017` | Ofcom 2017 |
| `nhk-jba` | `nhk-jba-2020` | NHK/JBA 2020 |

* An identifier names one edition and never moves to another. A new edition is a new rule set with an identifier of its
  own.
* The older edition stays selectable by its name when the limits differ, as ADR 0010 says. When they are the same, its
  identifier can go, but only with a breaking change.
* Moving an identifier to another edition, or removing it, is a breaking change.
* Without `--rule-set` only the newest edition of each standard runs. That a newer edition takes the place of an older one
  there is not a breaking change.
* An identifier has letters, digits and hyphens only. With a dot, a TOML file would need quotes around it as a key, and a
  CSS selector would have to escape it.
* The edition is the one whose text the rule set follows. The rule set for WCAG follows WCAG 2.2 and is still the one
  choice for WCAG 2.0, 2.1 and 2.2, as ADR 0010 decided. The full name says so.
* The short names carry the edition too. The full name and the field with the edition stay as they were.
* The command refuses an identifier without its edition like any other unknown one, and asks "Did you mean
  ofcom-2017?". It suggests a rule set when what was typed names that one alone. Text with a letter does so when it is whole
  words and numbers of the identifier that follow each other, when it begins the full name, or when it holds the
  identifier. `itu-r-bt1702-2` gets no suggestion, because no identifier names that edition. For WCAG, `wcag-2-3-1`
  and the identifier with 2.0 or 2.1 count like the full name, because the rule set stands for those editions too.
* The comparison of a release with the one before reads the identifiers of 0.7.1 under their new names. This
  exception to [ADR 0318](0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md) serves the
  release of version 1.0.0 alone and goes after it.
* The renamed values raise the major number of the report's schema
  ([ADR 0732](0732-the-report-of-version-1-0-0-has-schema-version-5-0.md)).

### Consequences

* Good, because a pipeline that names a rule set keeps its limits until someone changes the name.
* Good, because the command line in a log says which edition was checked.
* Bad, because every command and program that names one of the six old identifiers has to change once.
* Bad, because someone who names a rule set and wants the newest edition has to notice it and change the name.
* Bad, because a run without `--rule-set` can fail a video after an update that it passed before, under a newer edition
  with other limits. The report names the edition. Whoever is held to one names the rule set.
* Bad, because `wcag-2-2-sc-2-3-1` is hard to read. The short name for people is "WCAG 2.2 SC 2.3.1".

### Confirmation

* `crates/seizurecheck-cli/tests/cli.rs`: the lists `IDENTIFIERS` and `SHORT_NAMES`, and
  `an_unknown_rule_set_lists_the_known_identifiers` with the six identifiers of version 0.7.1.
* `xtask/src/results.rs`: `finds_the_rule_sets_of_a_release_that_named_no_edition`.
* On 28 December 2026 the programs before and after this change checked the 1,171 media files of the repository's
  tests. With the old names and the old schema version put back, the exit code, the summary or message, the JSON report
  and the HTML report were the same for each file: 640 with a verdict and 531 without one.
* The same day `cargo xtask real-footage` checked the public clips with the new program and put the old names and
  schema version back before it computed the digest of each report. All verdicts and digests were the recorded ones.

## Pros and Cons of the Options

### The edition in every identifier, which never moves

Each identifier ends with the year or the number of its edition, or holds the version of the document.

* Good, because the name alone says what was checked.
* Good, because a new edition breaks no command: the older name goes on meaning the older edition.
* Bad, because a user has to know the edition. The message and `--help` give it.

### The current edition without its name, an older one with it

The rule of ADR 0523: `itu-r-bt1702` means the current edition, and an older one that stays gets `itu-r-bt1702-3`.

* Good, because the name of the standard is enough.
* Good, because a user who wants the newest limits gets them with the update.
* Bad, because the same command checks against other limits after an update. Someone held to BT.1702-3 finds out from the
  changelog or from a changed verdict.
* Bad, because a contract that names an edition can't be written into the command before a newer one exists.

### The edition in the report only, with an option that demands one

The identifiers stay without an edition, and an option such as `--edition 11/2023` ends the run when the program follows
another.

* Good, because no command has to change today.
* Bad, because it only refuses. After an update, a user held to the older edition has no verdict.
* Bad, because one option can't name the editions of six rule sets.

## More Information

ADR 0523 rejected the edition in every identifier because each new edition would break every script. It doesn't when a new
edition is a rule set of its own and the older name stays.
