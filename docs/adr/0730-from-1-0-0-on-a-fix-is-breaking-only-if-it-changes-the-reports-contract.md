---
status: accepted
date: 2026-12-29
decision-makers: [martinfrancois, "implementing coding agent, for the identifiers that stop appearing and the wrong descriptions"]
consulted: ["coding agent that coordinates the milestones to version 1.0.0, which confirmed those parts"]
informed: [Future maintainers and coding agents working on this repository]
---

# From 1.0.0 on a fix is breaking only if it changes the report's contract

## Context and Problem Statement

From version 1.0.0 on a breaking change needs a new major version
([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)). That record calls a change breaking when a command,
a script or a check of the exit code, which worked with the last release, fails or reads a value whose meaning
changed. By these words many fixes would be breaking: a damaged file that wrongly got a verdict is refused, and the
script that relied on the verdict fails. The words also say nothing about a new rule set, a changed default, a file
format or an operating system. Which changes need a new major version?

## Decision Drivers

* A wrong verdict must be put right in the next release, not in the next major version.
* Whoever stays on one major version doesn't have to change commands, scripts or programs that read the report.
* Whoever wants the best protection gets a new standard without doing anything.
* Two people who sort the same change come to the same answer.

## Considered Options

* A fix is breaking only in the report's contract, and a list says what else is
* Every change that can alter a verdict or the exit code of a file is breaking
* Only the options, the exit codes and the JSON report count

## Decision Outcome

Chosen option: "A fix is breaking only in the report's contract, and a list says what else is",
decided by martinfrancois on 2026-12-28, with the exception for the JSON report on 2026-12-29.

**The rule.** A change that makes seizurecheck behave the way it was meant to is a fix and no breaking change. That
also holds when a file is newly refused or newly judged, or when a verdict changes.

**The exception.** A fix that changes the form or the meaning of a field in the JSON report is breaking, because
programs that read the report have to be adapted. From 1.0.0 on, whatever raises the major number of `schema_version`
([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)) also raises the major version of
seizurecheck. That goes before every other row of the table. A fix that only corrects a wrong value, while the field
keeps its documented form and meaning, is a plain fix. When the form or the meaning itself is wrong, adding a second,
correct field and leaving the first as it is needs no new major version.

| What changes | Breaking | Not breaking |
| --- | --- | --- |
| File formats | Support for a format that worked as intended is dropped | A file is refused or judged because of a fix |
| Rule sets | One is removed or renamed. One no longer runs by default, except in a rare case such as a standard that turned out to be useless. An identifier moves to another edition | A new one that runs by default. The newest edition of a standard takes the place of the older one in the default check |
| Readings of a standard | | An unclear passage is read in another way, with strong evidence that the new way follows the standard or its intent more closely |
| Defaults, such as the assumed screen | One that can change a verdict is changed on purpose | The old value was a bug or a misreading |
| Options | One is removed, renamed or gets another meaning | A new one |
| Exit codes | One is removed or gets a new meaning. A cause moves to another code although the old one was right for it | A cause moves because its old code was wrong for it, also to a new code. The old code keeps its own meaning |
| JSON report | A field is removed, renamed or changes its form or meaning, also in a fix. A value moves from one place to another or leaves its documented form, such as two characters where the form says one | A new field, also a second, correct one beside a wrong one. A value that is really new, in the documented form. A wrong value is corrected, and the field keeps its documented form and meaning. A wrong description is corrected, and the value was the intended one and doesn't change |
| Operating systems | The newest version of a supported system no longer works, or a system is given up on purpose | An older version no longer works |
| What a person sees, and the cost | | A new warning. Other wording or another look of the texts and the HTML report. More time or memory |

**Identifiers that stop appearing.** The implementing coding agent worked this out from the rule on readings;
it is not martinfrancois's own decision. An identifier of an interpretation, an evidence note or an entry in
`not_covered` can stop appearing when what it names is gone: the reading, the lack of evidence or the gap. That is not
breaking and raises no major number. Otherwise every better reading of a standard would need a new major version.
Renaming one while what it names stays is breaking. An identifier that is gone is never used for anything else. A value
of a fixed list stays in the schema until the major number goes up, even when no report has it any more. Removing or
renaming the identifier of a rule set stays breaking, as the table says.

Which interpretations a report lists depends on the rule set, and for many also on the video or the options. Which
entries `not_covered` has depends on the file and the options, except `moving-flashes`, which is in every report today.
So is the evidence note `red-distance-has-thin-evidence`. A program could rely on one that is always there, so
[Reading the output](../reading-the-output.md#reading-the-json-report-with-a-program) says that any can stop appearing.

A fixed value that nothing writes stays as a variant of its enumeration in
`crates/seizurecheck-report/src/model.rs`. The schema is generated from it, and
`checked_in_schema_matches_the_types` shows it when the value goes.

**Wrong descriptions.** The implementing coding agent worked this out too. Correcting the description of a field in the
report is not breaking when the value was the intended one and doesn't change. The report stays the same, so no program
that works today stops working. The release notes name the correction, because a program written from the wrong
description has misread the value all along.

**Editions.** When a standard gets a new edition, only the newest one runs without `--rule-set`. The older one stays
selectable by its name when the limits differ
([ADR 0010](0010-current-editions-only-one-wcag-choice.md)). Why each identifier names one edition is in
[ADR 0731](0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md).

**Operating systems.** Only the newest version of each system is officially supported: the newest macOS, Windows 11,
and for Linux the current Ubuntu LTS. Ubuntu is the one the checks run on; the program needs no system library, so
other distributions work too. Every older version is best effort. A pull request that fixes something there is
welcome as long as it has no significant drawback, but nothing is tested on purpose to keep an older version working.
[Issue 1207](https://github.com/martinfrancois/seizurecheck/issues/1207) plans a pull request that opens by itself when
a new version is out.

The rule makes Intel Macs best effort, since macOS 27 runs on Apple silicon only. martinfrancois confirmed this on
2026-12-28. The program for them is still built and released.

The macOS checks therefore run on macOS 27. GitHub names that runner `xcode-27`, after its Xcode, and not `macos-27`.
The release archives are still built on macOS 26. The linker and the SDK of a build come from the runner's Xcode, and
GitHub has no macOS 27 runner for Intel. So both archives are still built with the same Xcode version.
[The check of a published release](../../.github/workflows/published-release.yml) runs the one for Apple silicon on
macOS 27.

**Verdicts.** A change that can alter a verdict raises the analysis version of that rule set, as
[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md) says, whether it is breaking or not.

**Until 1.0.0** nothing changes: a breaking change raises the minor version, and a changed verdict is marked as one too.

### Consequences

* Good, because a wrong verdict or a wrong refusal is put right in any release.
* Good, because a program that reads the report as
  [Reading the output](../reading-the-output.md#reading-the-json-report-with-a-program) says keeps working until the next
  major version of seizurecheck.
* Good, because a new standard protects everybody who checks all rule sets as soon as they update.
* Bad, because an update within one major version can let a video fail that passed before. Whoever needs the same
  results stays on one version of seizurecheck and compares the analysis versions, as
  [the page for automatic use](../automatic-pipeline.md#all-rule-sets-or-named-ones) says.
* Bad, because a run without `--rule-set` can check against a newer edition after an update. Whoever is held to one
  edition names its rule set.
* Bad, because a field whose form or meaning is wrong stays in the report until the next major version. With a second
  field beside it, the report says one thing in two ways until then, against
  [ADR 0631](0631-the-report-says-one-thing-in-one-way.md).
* Bad, because an older version of an operating system can stop working in any release.
* Bad, because somebody has to judge whether the old behaviour was meant that way. The pull request says why, and the
  decision records and specifications show what was meant.

### Confirmation

`CONTEXT.md` defines the term, and [Default workflow](../agents/default-workflow.md#from-version-100-on) says how to
sort and mark a change. The release steps in [Releasing](../releasing.md#cut-a-release) read every merged pull
request for a breaking change that is not marked. No test can tell whether a change is a fix.

## Pros and Cons of the Options

### A fix is breaking only in the report's contract, and a list says what else is

What counts is whether seizurecheck was meant to behave the old way, and a table sorts the rest. In the JSON report,
what counts is whether programs that read it have to be adapted.

* Good, because nearly every fix reaches everybody at once.
* Good, because the list also covers rule sets, defaults, file formats and operating systems.
* Bad, because the line between a fix and a change of mind needs a judgement.

### Every change that can alter a verdict or the exit code of a file is breaking

A new major version comes whenever a video could pass, fail or be refused where it was not before.

* Good, because no video that passed can fail within one major version.
* Bad, because nearly every improvement of the analysis or of FFmpeg would need a major version, or would wait for
  the next one while verdicts are known to be wrong.
* Bad, because a major version would then say little about whether a script still works.

### Only the options, the exit codes and the JSON report count

What the README said before.

* Good, because it is short.
* Bad, because a rule set could stop running by default, or a file format be dropped, in any release.

## More Information

This narrows [ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md), whose definition holds until 1.0.0,
[ADR 0732](0732-the-report-of-version-1-0-0-has-schema-version-5-0.md) in which identifiers may not go away,
[ADR 0631](0631-the-report-says-one-thing-in-one-way.md) in that a wrong field can stay beside a correct one, and
[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md) in what the tool version covers.
[ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md) still says what raises the major number
of `schema_version`. This record adds that the major version of seizurecheck then goes up too, and that neither
an identifier that stops appearing nor the correction of a wrong description raises either number.
