---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A verdict judges the pictures, and viewer warnings stay out of the report

## Context and Problem Statement

Two of the texts let a viewer warning, a notice to the audience before the video, take part in the
decision. The guidance notes to Rule 2.12 of the Ofcom Broadcasting Code (Issue Twelve, 18 July
2017) say a viewer warning should stand in for the guidelines only if editorially justified, and
point to Annex 1, which seizurecheck checks. Clause 5.2.5 of the 2014 draft of ISO 9241-391, which the
provisional rule set is built from, requires a prior viewer warning when the images can't be changed
to meet 5.2.1 and 5.2.3. The [Ofcom digest](../standards/ofcom-annex-1-2017.md) and the [ISO
digest](../standards/iso-9241-391-provisional.md) left open whether the report mentions these
routes, for the change that built the report. That change shipped without deciding it, so the report
says nothing about them today. seizurecheck reads a video file. It cannot see whether a viewer warning
is given before the video, or whether a broadcaster judged one justified. Does the report say
anything about viewer warnings?

## Decision Drivers

* A verdict is a definite pass or fail against the limits of one standard
  ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* seizurecheck takes files in and gives verdicts out
  ([ADR 0026](0026-version-1-scope-files-in-verdicts-out.md)); what happens around the broadcast
  is outside the file.
* A fail must not read as if something else could make it acceptable.
* The user docs must say what a verdict covers.

## Considered Options

* The verdict judges the pictures, and the user docs say a viewer warning changes no verdict
* A note under every Ofcom and ISO failure that names the viewer warning
* An option that turns a failure into a pass when the user says a viewer warning is given

## Decision Outcome

Chosen option: "The verdict judges the pictures, and the user docs say a viewer warning changes
no verdict", because seizurecheck cannot see a viewer warning, and a sentence about viewer warnings
next to a failure would read as a way around a limit.

* The report and the summary stay as they are: no text about viewer warnings.
* `docs/reading-the-output.md` says that a verdict judges the pictures alone, and that a viewer
  warning before the video changes no verdict.
* The two digests point at this record in place of "open".

### Consequences

* Good, because a fail means the same under every rule set: the pictures break a limit.
* Good, because nothing in the report depends on facts outside the file.
* Bad, because a reader of an ISO failure learns from the digest, not from the report, that the
  provisional text then requires a prior viewer warning.

### Confirmation

`docs/reading-the-output.md`, section "What a verdict means", holds the sentence on viewer warnings.
The rows "Rule 2.12" in `docs/standards/ofcom-annex-1-2017.md` and "Prior viewer warning (5.2.5)" in
`docs/standards/iso-9241-391-provisional.md` link this record. A change that adds text about viewer
warnings to `crates/seizurecheck-report/src/html/view.rs` or `crates/seizurecheck-cli/src/summary.rs`
supersedes it.

## Pros and Cons of the Options

### The verdict judges the pictures, and the user docs say a viewer warning changes no verdict

The report keeps its present wording, and the page that explains the output says what a viewer
warning does and does not change.

* Good, because the report states only what seizurecheck measured.
* Bad, because viewer warnings are one page away from the verdict.

### A note under every Ofcom and ISO failure that names the viewer warning

Each failure under these two rule sets gets a sentence such as "Rule 2.12 lets an editorially
justified viewer warning stand in for the guidelines".

* Good, because a broadcaster sees the route where the failure is.
* Bad, because the sentence can read as a way to accept a failure, which ADR 0007 rules out.
* Bad, because Ofcom's guidance limits the route to an editorial justification seizurecheck can't
  judge.

### An option that turns a failure into a pass when the user says a viewer warning is given

A command-line option such as `--warned` changes the verdict of Ofcom and ISO.

* Good, because it models the text's route.
* Bad, because the verdict would then rest on a statement about something outside the file.
* Bad, because it changes what a pass means from one run to the next.
