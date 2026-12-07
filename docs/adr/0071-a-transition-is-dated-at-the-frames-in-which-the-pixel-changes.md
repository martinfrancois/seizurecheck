---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A transition is dated at the frames in which the pixel changes

## Context and Problem Statement

A pixel has a transition at a frame when its luminance is a new high or low that differs from a
sample of the last 66 ms by the critical difference
([ADR 0043](0043-a-transition-reaches-the-critical-difference-within-66-ms.md)). Read literally,
that also holds at the frames after the change, for as long as the old level is inside the 66 ms:
a pixel that went from black to white at one frame and then stays white is still a new high
against the black sample. At 30 frames per second the 66 ms hold one earlier frame, so this never
happens. At 60 frames per second a step is reported at three frames in a row.

Counting does not notice, because the repeats continue the run the step started
([ADR 0044](0044-count-runs-of-transitions-in-a-half-open-second.md)). The synchrony gate of the
Trace Center 2024 proposal does
([ADR 0046](0046-trace-2024-admits-transitions-through-a-synchrony-gate.md)): it adds up the
pixels with a transition in the same direction "dated within" 20 ms of a frame. With the repeats,
an area that changed 33 ms ago still counts as changing at 60 frames per second, and two areas
that change 33 ms apart add up there while the same video at 30 frames per second keeps them
apart. WCAG's fine pattern test compares the transitions of one frame in the same way.

A red transition has the same shape
([ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)): a pixel that
turned red and stays red still has a far colour that is no saturated red inside the 66 ms. Red
transitions go through the same gate and the same fine pattern test. At which frames is a
transition dated?

## Decision Drivers

* The same video must get the same verdict at 30 and at 60 frames per second where its changes
  are equally far apart in time.
* The analysis model says that below 50 frames per second the gate sees one frame's transitions.
* Trace's synchrony set expects two areas one frame apart, 33 ms, to stay apart.
* The verdicts of the rule sets that are already released must not change.

## Considered Options

* Every frame at which the rule of ADR 0043 holds
* The frames in which the pixel differs from the frame before
* The first frame of a run only
* Drop the repeats inside the admission rules only

## Decision Outcome

Chosen option: "The frames in which the pixel differs from the frame before", because it is what
"reaches a new high or low" says about a single frame, it makes the gate measure the 20 ms the
proposal names at every frame rate, and it leaves every count as it was.

A pixel has a luminance transition at a frame only when its luminance at that frame differs from
its luminance at the frame before. The rest of the rule of ADR 0043 is unchanged. A change that
takes several frames to reach the critical difference, or that goes on after reaching it, has a
transition at each frame in which the pixel still moves in that direction.

A pixel has a red transition at a frame only when its code values at that frame differ from the
frame before. The rest of the rule of ADR 0048 is unchanged. The code values decide, and not the
luminance, because a red and a far colour can be equally bright.

Why no count changes: when the rule of ADR 0043 holds at a frame whose luminance equals the frame
before, it also holds at the frame before, in the same direction. The search from the frame
before meets the same samples in the same order, and reaches at least as far back. So a repeat
always follows a transition of the same direction without another in between, which makes it a
member of the same run. A run counts once, at its first member, and fast flashes merge by the
first members of their runs.

The same holds for red. When the red rule holds at a frame whose code values equal the frame
before, the frame before has the same saturated-red flag and the same chromaticity, so the sample
that decides is at least two frames back. It is inside the 66 ms of the frame before too, and it
is the newest sample there that differs in the flag and is far enough. So the frame before has a
red transition in the same direction, and the repeat is a member of its run.

Deciding steps of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step
1b. `trace24_30fps_sync01` expects areas 33 ms apart not to add up, and the reading that keeps
that at every frame rate is this one.

### Consequences

* Good, because two areas add up under the Trace proposal when they change within 20 ms of each
  other, and not when one changed up to 86 ms before the other.
* Good, because the fine pattern test of WCAG compares the pixels that change in a frame.
* Good, because the results of ITU-R BT.1702-3, Ofcom and ISO 9241-391 are the same as before,
  for luminance flashes and for red flashes, so their analysis versions stay.
* Bad, because a slow rise in real video with noise on it still has a transition at every frame
  in which the noise sets a new high. That is the rule of ADR 0043 and is not changed here.
* Bad, because a red area in real video rarely holds its code values exactly. A pixel that
  turned red and then moves by one code value has a red transition again at that frame, for as
  long as the far colour is inside the 66 ms, and the gate adds it to an area that changes then.
  A luminance transition repeats only on a new high or low, a red one on any change. Under the
  synchrony gate this errs to the strict side. Under the fine pattern test of WCAG 2.3.1 it can
  err to the lenient side: a repeat beside pixels that change the other way in that frame can
  put their box in balance, and their transitions are then dropped. Comparing chromaticity with
  a tolerance would need a number no text gives.
* Neutral, because a pixel that does not change is skipped after one comparison, which is less
  work for still content.

### Confirmation

In `crates/seizurecheck-core/tests/flash/synchrony.rs`, two areas that reach a quarter of the window
only together fail one frame apart at 50 and 60 frames per second, 20 ms and 16.7 ms, and pass at
20.4 ms and at 33.3 ms, at 49, 30 and 60 frames per second. At 240 frames per second four frames
apart are in step and five are not. In `red_windows.rs`, two red areas pass two frames apart at
60 frames per second and fail one frame apart.
`crates/seizurecheck-core/tests/flash/result_digest.rs` pins the results of the three released rule
sets on Trace's videos, and the tests of `frame_rates.rs`, `fast_flashes.rs` and `red.rs` hold
their counts at 50 to 240 frames per second.

## Pros and Cons of the Options

### Every frame at which the rule of ADR 0043 holds

A level that was reached keeps its transition while a sample that differs by the critical
difference is inside the 66 ms.

* Good, because it is the pseudo-code of the analysis model as written.
* Bad, because the gate then adds up areas that changed up to 86 ms apart, at any frame rate
  above 30.3 frames per second.
* Bad, because the same video gives different verdicts at 30 and at 60 frames per second.

### The frames in which the pixel differs from the frame before

A transition needs a change at its own frame: of the luminance for a luminance transition, of
the code values for a red transition. Everything else stays as ADR 0043 and ADR 0048 say.

* Good, because the date of a transition is a frame in which something happened.
* Good, because at 30 frames per second and below nothing changes at all: the 66 ms hold one
  earlier frame there.
* Neutral, because a change spread over several frames keeps one transition per frame.

### The first frame of a run only

A transition is dated at the frame in which its run starts. Later members of the run are not
transitions for the admission rules.

* Good, because noise on a level that was reached can't extend the transition.
* Bad, because two areas that both rise over three frames, one starting 25 ms after the other,
  would not add up although they rise together for most of that time. Where Trace's sets are
  silent the stricter reading applies, and this is the lenient one.
* Bad, because the admission rules would need the direction of each pixel's last transition, a
  second copy of state the counting stage keeps.

### Drop the repeats inside the admission rules only

Detection reports as before, and the synchrony gate and the fine pattern test skip a transition
whose pixel did not change.

* Good, because detection stays untouched.
* Bad, because the admission rules would need the luminance and the code values of two frames,
  which only detection holds.
* Bad, because one stage would report transitions that the next has to take back.

## More Information

The lookback reaches a second earlier frame from 30.3 frames per second up, where two frame
periods fit into 66 ms. Trace's media are all at 30 frames per second, so no Trace video can tell
the options apart. The pinned digests of ITU-R BT.1702-3, Ofcom and ISO 9241-391 did not change
when the rule was added for luminance transitions, and not when it was added for red
transitions.
