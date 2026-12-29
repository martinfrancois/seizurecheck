---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Processor only, and a benchmark in CI instead of a speed target

Narrowed by [ADR 0127](0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md):
the benchmark runs when someone starts its workflow by hand, not in every CI run, and fails when
the head takes a quarter longer than the base.

Narrowed by [ADR 0405](0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md): the
benchmark also runs on pull requests and pushes to `main` that change the analysis or the benchmark,
and every night, against a pinned commit too.

Narrowed by [ADR 0693](0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md):
version 1.0.0 has a time limit for one film on one machine. The specs still name no speed.

## Context and Problem Statement

martinfrancois's brief asked that the tool "should have a good performance"
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 17:13:31 UTC). The agent
proposed a number (18:34:29 UTC): a 1080p video at 30 frames per second analysed at 5 times playback
speed on a 4-core laptop. 1920 x 1080 x 30 is 62.2 million pixels per second, so 5 times is 311
million per second, about 78 million per core. That was an estimate, not a measurement. What does
"good performance" mean for seizurecheck?

## Decision Drivers

* Verdicts must be identical on every platform ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* Long films and batch runs must not take hours.
* The code must stay readable for maintainers and reviewers.
* A graphics card path means a second code path that must give identical verdicts.

## Considered Options

* Several times faster than real time on an ordinary laptop, processor only
* Real time is enough
* As fast as possible, using the graphics card where there is one
* Processor only, a compiled language, straightforward fast code and a benchmark in CI

## Decision Outcome

Chosen option: "Processor only, a compiled language, straightforward fast code and a benchmark in
CI", because martinfrancois reframed the question as choosing the right platform and writing fast
code without blowing up complexity, rather than meeting a number.

Rules that follow:

- Processor only, no graphics card. A graphics path may come later only if it is simple and gives
  identical verdicts.
- Speed comes from a compiled language ([ADR 0023](0023-rust-for-the-core.md)) and straightforward fast code, with
  no hand-tuned tricks that make the code hard to follow.
- No fixed speed number in the spec. A benchmark runs in CI, reports the measured speed and fails on
  a clear slowdown.
- Identical verdicts on every platform rank above speed whenever the two conflict.

Origin: interview decision by martinfrancois, Q8, 2026-11-13. He did not pick an option; he answered
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:37:22 UTC):

> To me it's about choosing the right platform to build it, for example I think Python and
> TypeScript probably aren't fast enough (right?). I also want the code to be written to be
> performant where possible without blowing up the complexity and let's keep it CPU only without GPU
> for now to not make it too complex unless it's simple

The agent then dropped the number and recorded the rules above (18:37:45 UTC). It also answered his
question: plain Python loops are far too slow for per-pixel work and NumPy fits per-pixel state with
branching badly; TypeScript has no good access to vector instructions and no solid FFmpeg binding.

A further rule applies that was not discussed in the interview: martinfrancois's standing rule that
a performance change must be measured, keeping only measured wins and listing dropped attempts in
the pull request.

### Consequences

* Good, because one code path runs everywhere, and CI and servers need no graphics card.
* Good, because the benchmark catches slowdowns without a target that could push the code toward
  tricks.
* Bad, because nobody can promise a user a speed in advance.
* Bad, because "a clear slowdown" needs a threshold that tolerates run-to-run noise; the change that
  adds the benchmark must set and record it.

### Confirmation

The benchmark job in CI reports the speed on fixed inputs and fails on a slowdown beyond its
recorded threshold. [ADR 0127](0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md)
records the threshold, and the benchmark reports the speed in milliseconds per frame. Pull
requests that claim a speed-up include the measurement.

## Pros and Cons of the Options

### Several times faster than real time on an ordinary laptop, processor only

The agent's proposed target: 1080p30 at 5 times playback speed or better on a 4-core laptop, all six
standards in one pass; a one-hour video in 12 minutes or less.

* Good, because users know what to expect.
* Bad, because the number was an estimate, and holding to it could push the design toward
  complexity.

### Real time is enough

A one-hour video takes up to an hour.

* Good, because it is the simplest to build and leaves the most freedom in language choice.
* Bad, because it is slow for batch work and long films.

### As fast as possible, using the graphics card where there is one

A graphics card path next to the processor path, used whenever a card is present.

* Good, because it is the fastest on machines with a graphics card.
* Bad, because it means two code paths that must give identical verdicts, and drivers differ per
  platform.

### Processor only, a compiled language, straightforward fast code and a benchmark in CI

martinfrancois's reframing as recorded above.

* Good, because speed is measured and guarded without fixing a number in advance.
* Bad, because there is no stated speed to advertise.

## More Information

Language comparison and measured facts: [language and decoding
stack](../research/language-and-decoding-stack.md). Interview trace: [design
interview](../design-interview-2026-11-13.md), Q8.
