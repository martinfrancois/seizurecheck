---
status: accepted
date: 2026-12-12
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# A failure says what share of it looks like motion over non-repeating content

## Context and Problem Statement

Harmless motion can fail a rule set, because seizurecheck counts motion as flashing
([ADR 0140](0140-motion-stays-in-the-flash-count.md), [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)).
A reader then judges each such failure from the still frames of the HTML report. Attempt 6 of
issue 37 could tell, per tile and frame, whether the change is explained by motion over content
that does not repeat within about five steps along it. It lets every harmless clip of the
reference set pass but misses a blurred laser grid under two rule sets, so it may not decide a
verdict. [Issue 396](https://github.com/martinfrancois/seizurecheck/issues/396) asks for it as a
note. Where does the note go, what does it say, and what does it cost?

## Decision Drivers

* No verdict, failure, area or count changes ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* A passing analysis pays nothing: the step runs only on the failing spans.
* The step must run on the analysis threads, not on one thread as attempt 6 did.
* The note names its reading, so a reader can look it up.
* The same numbers on every platform and every number of threads
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md),
  [ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)).

## Considered Options

* A new top-level `motion` field on each failure
* The motion share beside the balanced transitions
* A new interpretation with its own listing

## Decision Outcome

Chosen option: "The motion share beside the balanced transitions", because that note already runs
only on failures for luminance flashes, already goes to the summary, the JSON and the HTML report,
and already carries the words that tell a reader what the numbers mean. The JSON report's
`balanced_transitions` gains a `motion` object with the transitions it found, their share and the
reading `motion-over-non-repeating-content`, or null when it found none. The HTML report and the
summary add the share and the reading to the sentence they already print. The share is a share of
the failure's transitions, the same count the balanced share divides by, not a share of an area:
a pixel that changes in several frames contributes one transition per frame, so the reports say
"transitions" wherever they print it.

The measurement reads the luminance of the failing frame and the two frames before it, running
across the analysis threads. Each tile searches every whole-pixel shift up to its reach against
the frame before, starting with the zero shift so stationary or uniform tiles explain nothing.
A non-zero best shift within a quarter of the critical difference must also pass a backward
check (the frame before that, moved by the same shift, matches the frame before within the same
residual) and a repeat test (the picture does not repeat within five steps along or against the
shift). A transition of the flash area counts as motion when its tile passes all three checks
and the shifted pixel matches within that residual.

The note names no interpretation of the rule set and does not rest on one: the reading is
informational and no lenient reading is evaluated for it. No analysis version rises, because no
verdict can change. The JSON schema stays at 1.0 and no analysis version rises before the first
release ([ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md)), even though
`BalancedTransitions::new` gains the motion count and the report gains the `motion` field; no
earlier format is kept readable.

### Consequences

* Good, because every harmless clip's motion failure can carry a number a reader checks.
* Good, because a passing analysis and a still picture cost nothing.
* Bad, because the share sits under `balanced_transitions`, whose name speaks of balance.
* Bad, because the repeat test cannot tell a blurred laser grid from non-repeating content, so
  the note can be silent or low on a real hazard.
* Neutral, because the pinned example reports and the smoke digest change while the verdict part
  of the digest stays.

### Confirmation

* `cargo test -p seizurecheck-core --test flash balanced_transitions` keeps every pinned balance
  number, with the motion path running beside it.
* `cargo test -p seizurecheck-report --test json` and `--test html` check the report form.
* The motion path reads only frames of a failure, and the bands combine in their order, so the
  numbers do not depend on the thread count.

## Pros and Cons of the Options

### A new top-level `motion` field on each failure

A new field would put the motion numbers beside the failure's measured values instead of inside
the balanced-transitions note.

* Good, because its name would not tie the numbers to balance, which they do not measure.
* Bad, because every reporter, the summary, the JSON schema and the HTML report would each need a
  new place for it, and the failure would carry two notes that say similar things.

### The motion share beside the balanced transitions

The motion share sits in the balanced-transitions object and extends the sentence that already
prints the balanced share in the summary, the JSON and the HTML report.

* Good, because that note already runs only on failures for luminance flashes, already reaches
  every report form, and already carries the words that tell a reader what the numbers mean.
* Good, because no verdict, failure, area or count changes, and a passing analysis pays nothing.
* Bad, because the share sits under `balanced_transitions`, whose name speaks of balance.
* Bad, because the repeat test cannot tell a blurred laser grid from non-repeating content, so
  the note can be silent or low on a real hazard.

### A new interpretation with its own listing

A new interpretation would name the reading in the failure's interpretation list, like the
reading that motion counts as flashing.

* Good, because a reader could look the reading up beside the other interpretations a verdict
  rests on.
* Bad, because the note rests on no interpretation and changes no verdict, so listing it there
  would say it decided something it does not.
* Bad, because a lenient reading would have to be evaluated for it, and none is defined.
