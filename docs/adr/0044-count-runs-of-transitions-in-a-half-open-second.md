---
status: superseded by [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md)
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Count runs of transitions in a half-open one-second window

[ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md) replaces this decision: it
keeps the count and ends a run when the pixel's last transition has left the counting window.

## Context and Problem Statement

All standards forbid more than three flashes within any one second, which ITU-R BT.1702-3 spells
out as six changes in luminance. The texts leave open whether a change in several steps is one
transition or several, when a multi-step transition happens, and whether a seventh transition
exactly one second after the first is inside "any one-second period". ITU-R and Ofcom add pacing
allowances: leading edges 360 ms apart at 50 Hz, 334 ms at 60 Hz, or 9 frames. How does seizurecheck
count?

## Decision Drivers

* Trace's lists put the seventh transition 29 or 30 frames after the first at 30 frames per
  second.
* Frame rates such as 30,000/1,001 and variable timing must give exact results.
* The pacing allowances of ITU-R and Ofcom must hold.

## Considered Options

* Count every transition in a closed window
* Count alternating runs, each for as long as any of its members is in the window
* Count alternating runs dated by their first member in a half-open window

## Decision Outcome

Chosen option: "Count alternating runs dated by their first member in a half-open window", because
it is the only one of the three that reproduces Trace's lists.

Consecutive transitions in the same direction form one run. A run counts once and is dated by the
frame where the critical difference was first reached. A pixel exceeds the limit at time `t` when
more than 6 runs are dated in `(t - 1 s, t]`, compared on exact timestamps. Seven runs spanning
exactly one second pass. The pacing allowances follow from this and have no test of their own.
Ofcom's 9 frames are read as 360 ms.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1b for alternation, the date of a run and the half-open second; step 1a for reading Ofcom's 9 frames
as the 360 ms of ITU-R.

### Consequences

* Good, because results do not depend on how a frame rate is rounded.
* Good, because one rule covers ITU-R, Ofcom, ISO, WCAG, the Trace proposal and NHK/JBA.
* Bad, because a sequence with leading edges exactly 1/3 s apart passes although it is 0.67 ms
  short of ITU-R's 334 ms. The allowance is a sufficient condition in the text, and Trace expects
  a pass for ITU-R at exactly this spacing.
* Bad, because at 30 frames per second Ofcom's "9 frames" taken literally would be 300 ms and
  would pass a sequence that has seven transitions in 0.9 s. seizurecheck fails it.

### Confirmation

`30fps_alternating_01` must agree in all 16 videos for all five standards it names. Tests must
hold seven runs spanning 29 and 30 frames at 30 and at 30,000/1,001 frames per second, and the
table of frame rates in
[Analysis model](../architecture/analysis-model.md#pacing-allowances-are-consequences).

## Pros and Cons of the Options

### Count every transition in a closed window

Each transition counts, and a window includes both of its ends.

* Good, because it is the simplest reading.
* Bad, because it agrees with 124 of 138 broadcast expectations without alternation, and with 108
  of 138 with a closed window.

### Count alternating runs, each for as long as any of its members is in the window

Runs alternate, and a run stays counted until its last member leaves the window.

* Good, because it respects alternation.
* Bad, because Trace expects `30fps_alternating_01/f001c037` to pass: its runs' first members span
  30 frames and their other members 29. This option agrees with 126 of 138.

### Count alternating runs dated by their first member in a half-open window

Runs alternate, a run has one date, and the window excludes its older end.

* Good, because it agrees with 137 of 138 broadcast, 48 of 52 WCAG and 172 of 176 Trace
  expectations, and every disagreement is an error in the media.
* Good, because dating by the last member, the nearest alternative, fails
  `trace24_30fps_area_combo01/04m90c032_04n10f037`.
* Neutral, because the state per pixel is the direction of the last transition and the dates of
  its newest runs: seven, or eleven under NHK/JBA, whose relaxed tier counts up to 11.

## More Information

Why the allowances follow: any seven consecutive transitions contain two edges of the same kind
three flashes apart. With leading edges at least 334 ms apart those are at least 1.002 s apart, so
no window holds seven runs. At 25 frames per second, leading edges 9 frames apart pass and 8
frames apart fail, which is Ofcom's allowance. ITU-R states the same allowance as 360 ms, which is
the source for reading Ofcom's 9 frames as a time.
