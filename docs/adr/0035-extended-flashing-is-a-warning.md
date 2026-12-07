---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13, pending the four-step procedure"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Flashing that lasts more than 5 seconds draws a warning, not a fail, until measured

## Context and Problem Statement

ITU-R BT.1702-3 says flashing "lasting more than five seconds might constitute a risk even when it
complies"; Ofcom Annex 1 paragraph 2 says a sequence "lasting more than 5 seconds might constitute a
risk", and the ISO 9241-391 draft (5.2.4) makes the same point. None sets a threshold. The Trace
paper notes that the three standards "mention extended flashing … but none give any thresholds".
Tools that handle it:

- Harding FPA warns on near-limit activity "for at least 80% of the most recent 5 seconds".
- PEAT warns on "at least one third of that required for ITC/Ofcom failure in at least 80% of the
  images" over any 5 seconds.
- IRIS requires frames with 4 to 6 transitions per second to fill at least 4 s of a 5 s window.

The agent named this as one of the expected contested cases (18:48:43 UTC): "whether flashing longer
than 5 seconds fails a video or only draws a warning". No step 2 or step 3 run of
[ADR 0015](0015-four-step-procedure-for-interpretations.md) has been made for it. How does seizurecheck treat extended
flashing until then?

## Decision Drivers

* A fail must trace to a rule in the text ([ADR 0008](0008-standards-text-decides-over-harding.md)); the texts
  give none here.
* The texts still call it a possible risk, so a reader should be told.
* Harding and PEAT, the tools the texts' users rely on, warn rather than fail.

## Considered Options

* A warning in the report, not a fail
* A fail
* Ignore it

## Decision Outcome

Chosen option: "A warning in the report, not a fail", because no text gives a threshold to fail
against, while all three broadcast texts flag the risk, and the published tools warn.

The warning uses the best-supported published reading: near-limit activity in at least 80% of a
5-second window. What counts as near-limit is to be set by the change that implements it, through
the four-step procedure.

Origin: agent choice under martinfrancois's autonomy rule
([ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md)). It was never said to martinfrancois. It is
provisional: the change that implements extended flashing must run the four-step procedure, and if
that run shows a fail is right, a new record supersedes this one. martinfrancois can also reverse
it.

### Consequences

* Good, because users see the risk the texts name without a verdict the texts do not support.
* Bad, because a video with long near-limit flashing passes, with only a warning.
* Bad, because the warning's near-limit level is still open.

### Confirmation

The JSON result has a warnings list separate from the verdicts, and a generated test with sustained
near-limit flashing gets a pass with an extended-flashing warning under each broadcast rule set.

## Pros and Cons of the Options

### A warning in the report, not a fail

The report flags near-limit flashing in at least 80% of a 5-second window, and the verdict is
unaffected.

* Good, because it informs without overclaiming.
* Bad, because a warning is easier to ignore.

### A fail

The same condition fails the video under each broadcast rule set.

* Good, because it is the cautious side.
* Bad, because no text gives a threshold, so the fail would rest on seizurecheck's own number.

### Ignore it

seizurecheck neither warns nor fails on flashing that lasts more than 5 seconds.

* Good, because nothing is invented.
* Bad, because the texts name it as a possible risk.

## More Information

Sources with VERIFIED marks: [flash measurement details](../research/flash-measurement-details.md),
section 6. The [analysis model](../architecture/analysis-model.md#extended-flashing) says how the
span is measured, and [ADR 0051](0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md)
sets the level that counts as near the limit.
