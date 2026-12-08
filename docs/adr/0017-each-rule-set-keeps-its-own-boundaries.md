---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Each rule set keeps its own boundaries and measuring windows

## Context and Problem Statement

The six texts often state the same idea with a different boundary. Examples checked in the texts:

| Point | Wording by text |
| --- | --- |
| Red colour difference | ISO 9241-391 draft 5.2.3 and WCAG: more than 0.2. Trace 2024 proposal: "0.2 units or greater" |
| Flash area | ITU-R: "more than 25%"; Ofcom: "more than one quarter"; WCAG passes at "no more than" 25% of a 10° field; Trace 2024 sets the threshold where the summed area "equals or exceeds" the value |
| Flash count | ITU-R, Ofcom, ISO, WCAG: more than three flashes in a second. Trace 2024: more than 6 transitions |
| Area window when the screen is unknown | WCAG: its 341 x 256 CSS px rectangle. Trace 2024: 25% of any 416 x 416 CSS px region (a 23-inch 1920 x 1080 screen at 71.1 cm) |
| Stationary pattern | Ofcom and ITU-R attachment: more than five light-dark pairs over 40%. ISO 5.3.1: more than 8 pairs |

The boundaries differ only at exact values, but a test video built just at a threshold lands on
them. During the interview the agent showed the 416 x 416 rectangle only as a comparison (18:44:37
UTC) and reported the "more than" and "0.2 or greater" wordings without a decision on them.

Should seizurecheck harmonise these boundaries, or keep each text's own?

## Decision Drivers

* A verdict per named standard must follow that standard's text
  ([ADR 0007](0007-definite-verdict-per-standard-and-version.md), [ADR 0008](0008-standards-text-decides-over-harding.md)).
* Trace's test videos for each rule set are built at that rule set's thresholds.
* The default WCAG window was settled in [ADR 0021](0021-viewing-condition-default-with-override.md).

## Considered Options

* Each rule set keeps its own boundaries and windows
* Harmonise on the stricter boundary everywhere
* Harmonise on one standard's wording, for example ISO

## Decision Outcome

Chosen option: "Each rule set keeps its own boundaries and windows", because a verdict against a
named standard has to apply that standard's words, and the shared parts of the analysis (how a
transition is found, how area is summed) do not need a shared limit.

In particular: ISO and WCAG fail a red change of more than 0.2 and Trace 2024 one of 0.2 or more;
the 416 x 416 window applies to the Trace 2024 rule set only, and WCAG keeps its 341 x 256
rectangle; each rule set applies its own comparison at the area limit.

Origin: agent choice under martinfrancois's autonomy rule of 2026-11-13 19:24:21 UTC
([ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md)). It was never put to martinfrancois. It follows from
martinfrancois's choice of a verdict per named standard and is easy to change for one rule set at a
time. It is on the list of agent choices reported to him.

### Consequences

* Good, because each rule set can be checked line by line against its own text.
* Good, because Trace's threshold videos for each rule set test that rule set's boundary.
* Bad, because the same video can pass one standard and fail another at exactly a threshold. The
  report names the rule set and the clause, so the difference is visible.
* Bad, because every boundary is a separate parameter to test in each rule set.

### Confirmation

Each rule set's spec in `openspec/specs/` states its boundaries with the clause they come from.
Generated threshold tests for each rule set include a case exactly at each boundary, with the
expected verdict taken from that rule set's wording.

## Pros and Cons of the Options

### Each rule set keeps its own boundaries and windows

Every limit and comparison is a parameter of the rule set, taken from its text.

* Good, because verdicts follow the texts.
* Bad, because there are more cases to test.

### Harmonise on the stricter boundary everywhere

For example, fail a red change of exactly 0.2 under every standard.

* Good, because it is one rule and errs on the side of caution.
* Bad, because ISO and WCAG verdicts would contradict their own text at the boundary.

### Harmonise on one standard's wording, for example ISO

Use ISO's comparisons for all rule sets.

* Good, because ISO's definitions underlie WCAG's red rule.
* Bad, because the Trace 2024 rule set would no longer match its proposal or its test videos.

## More Information

- One boundary is unsettled inside a single text. ITU-R BT.1702-3 Guideline 1 splits the HDR rule at
  a darker image "below 160 cd/m2" and "not less than 160 cd/m2", with "more than 1/17" Michelson
  contrast, while Note 2 under Annex 2, Fig. 3 says "above this level" and "1/17 or more". The
  change that implements ITU-R HDR must settle this in its own decision record; the [ITU-R
  digest](../standards/itu-r-bt-1702-3.md) has the details.
  [ADR 0052](0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md) is that record.
- The wording of every boundary: the digests under `docs/standards/`, for example [Trace
  2024](../standards/trace-2024-proposal.md) and [WCAG](../standards/wcag-2-3-1.md).
- How transitions and area are measured: the [analysis model](../architecture/analysis-model.md).
