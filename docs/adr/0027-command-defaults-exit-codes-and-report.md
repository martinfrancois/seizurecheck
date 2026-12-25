---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois, "implementing coding agent, for the report contents, proposed unless martinfrancois objected"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Check every standard by default, exit 0, 1 or 2, and report each failure with its evidence

Narrowed by [ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md): a run writes the HTML report without being asked.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md):
code 2 means that the file is refused, and a run that could not finish exits with 3.

Narrowed by [ADR 0523](0523-an-identifier-of-a-rule-set-names-the-document-and-the-rule.md): the
option that selects rule sets is `--rule-set`, not `--standard`.

## Context and Problem Statement

The six rule sets differ a lot in strictness. Under the WCAG default a flash covering 1.05% of the
frame can fail, where the broadcast rules need 25% ([ADR 0021](0021-viewing-condition-default-with-override.md)).
Many videos will pass some standards and fail others. That matters most in CI, where the exit code
decides whether a build fails. What does the command check by default, how does it signal the
result, and what does the report contain?

## Decision Drivers

* A newcomer should get a useful result from one command.
* A CI gate must state which standards it answers to.
* A file the tool cannot read must never look like a pass.
* A reader must see which standard failed, where, when and why.
* Reading a report about a hazardous video must not itself be a hazard.

## Considered Options

* Check all six by default, and let the user name the ones that count
* Require the user to name the standards
* Check all six, and let the exit code reflect only a default subset

## Decision Outcome

Chosen option: "Check all six by default, and let the user name the ones that count", because a
newcomer gets the full picture from one command and anyone using it as a gate states which standards
they answer to.

Command behaviour:

- With no options seizurecheck checks every rule set and reports each verdict.
- `--standard` takes one or several rule sets.
- Exit code 0 when every selected rule set passes, 1 when any selected one fails, 2 when the tool
  could not analyse the file.

Report contents:

- JSON: one verdict per rule set. Each failure carries its start and end time, the clause it broke,
  the measured values next to the limit and the area involved. The result also records the
  interpretations relied on, the viewing condition, the tool version and analysis versions
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)), and a SHA3-256 fingerprint of the input
  file.
- HTML: one self-contained file with a timeline per rule set, a graph of flash counts over time, and
  still frames from each failure with the flashing area outlined.
- The report never plays the video or animates anything. Stills only, so reading a report about a
  hazardous video cannot itself trigger a seizure.

Origin: the command behaviour is martinfrancois's interview decision, Q16, 2026-11-13, with an
addition ([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:54:14 UTC):

> 1 but allow the user to also specify multiple standards and make it clear in our report which are
> violated why etc.

The report contents are the agent's proposal, made with Q16 "unless you object" (18:52:31 UTC);
martinfrancois's answer did not object and added the requirement that the report make clear which
standards are violated and why. The choice of SHA3-256 follows martinfrancois's standing rule to
prefer SHA-3 where the choice is seizurecheck's own, a rule not discussed in the interview. How the
HTML report looks is in [ADR 0028](0028-html-report-follows-the-owners-ui-standards.md).

### Consequences

* Good, because a CI job fails only on the rule sets it selected.
* Good, because exit code 2 keeps an unreadable file from passing a gate.
* Good, because each failure can be traced to a clause, a time span and a measurement.
* Bad, because a newcomer who runs seizurecheck without options will often see a WCAG fail next to
  broadcast passes; the report must explain why the rule sets differ.
* Bad, because still frames show less than the motion that caused a failure.

### Confirmation

Command-line tests cover each exit code, including an unreadable file giving 2 and a file that fails
only an unselected rule set giving 0. The JSON schema has the fields above, and report tests check
that the HTML contains no video, animated image or script-driven animation.

## Pros and Cons of the Options

### Check all six by default, and let the user name the ones that count

The command behaviour described above: every rule set by default, `--standard` to select, and the
exit code from the selected ones.

* Good, because the default is informative and the gate is explicit.
* Bad, because the default exit code is strict: any of six can fail it.

### Require the user to name the standards

The command refuses to run until `--standard` names at least one rule set.

* Good, because there are no surprises about what was checked.
* Bad, because a first-time user gets an error instead of a result and must know the standards
  first.

### Check all six, and let the exit code reflect only a default subset

Every rule set is checked and reported, but only a fixed default subset decides the exit code.

* Good, because it is friendlier in CI.
* Bad, because which subset is "the default" is a judgement about the user's country and industry
  that seizurecheck cannot make.

## More Information

Interview trace: [design interview](../design-interview-2026-11-13.md), Q16.
