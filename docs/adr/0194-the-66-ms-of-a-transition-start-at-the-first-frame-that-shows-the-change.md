---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13, and the coordinator chose the option on 2026-11-16"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The 66 ms of a transition start at the first frame that shows the change

Narrowed by [ADR 0235](0235-wcag-luminance-transitions-follow-adjacent-extrema.md) for WCAG luminance transitions.

Narrowed by [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): ITU-R BT.1702-3, Ofcom Annex 1,
ISO 9241-391 and the NHK/JBA guideline also count luminance and red flash transitions between
turning points without a limit of time, apart from the count within 66 ms, and a frame fails when
either count breaks the limit. The 66 ms alone stay for the Trace Center 2024 proposal and for
NHK/JBA scene changes.

## Context and Problem Statement

[ADR 0043](0043-a-transition-reaches-the-critical-difference-within-66-ms.md) finds a transition
where a pixel reaches a new high or low that differs by the critical difference from an earlier
sample at most 66 ms old. It measured the 66 ms between the time stamps of the two frames, so from
the last frame at the old level. At 30 frames per second the frame two back is 66.7 ms old, and a
change had to happen in one step.
[Issue 165](https://github.com/martinfrancois/seizurecheck/issues/165) shows what that lets through: at
30 frames per second the 8-bit sRGB greys 0, 77, 110, 77 in turn, which are 0, 14.84, 31.19 and
14.84 cd/m2, flash 7.5 times a second with a swing of 31 cd/m2 and passed all six rule sets,
whatever the swing, because no single step reaches 20 cd/m2. One blended frame on each side of a
flash is what frame blending in a standards conversion, motion blur and a strobe filmed off its
phase produce. The same pictures in a file at 60 frames per second, each shown twice, failed.

The 66 ms come from the Trace Center 2024 proposal, the only text that names a time. Its table
reads: "Qualifying duration (working value): The time over which a single transition may take
place of 66 ms or less", with the note that "a slow change in luminance or color that takes more
than 66 ms to reach or exceed the critical transition difference does not count as a flash
transition". The proposal takes the number from section 6.4.1 of
[Jordan and Vanderheiden 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/): "at common
frame rates of 24, 25, and 30 fps, a transition may take place over one or two frames. This is
congruent with sample videos that we have tested using the PEAT system, where two-frame
transitions fail and three-frame transitions do not. With a 66 ms time window, transitions may
take up to 4 frames for 50 fps and 60 fps content, up to 8 frames at 120 fps". Figure 8 of the
paper draws the window from the frame at which the level first changes: at 30 frames per second a
rise of 20, 33, 44 cd/m2 and one of 20, 26, 44 cd/m2 are marked as transitions, and one of 20, 28,
37, 44 cd/m2 is not.

So the paper counts two, four and eight frames where ADR 0043 counted one, three and seven. From
which frame do the 66 ms run, for which rule sets, and does a red transition follow?

## Decision Drivers

* A flicker must not pass because one frame of each change is blended.
* The same pictures must get the same verdict in a file of twice the frame rate.
* The [four-step procedure](0015-four-step-procedure-for-interpretations.md): a published source
  decides first, and the number in use has one source.
* Fades and dissolves must keep passing, and harmless footage must not start to fail under the
  rule sets of the published standards.
* An expectation of Trace's lists that is met is given up only for a reason from the texts.
* One mechanism for one concern: luminance transitions, red transitions and the strength of a
  scene change read the same earlier samples.
* The cost in memory and time is measured.

## Considered Options

* The 66 ms start at the first frame that shows the change, for luminance and red
* The 66 ms start at the last frame at the old level, as before
* 67 ms from the last frame at the old level
* A longer time, 100 or 200 ms
* No time limit
* The new rule for luminance, the old one for red
* The new rule under the Trace Center 2024 proposal alone

## Decision Outcome

Chosen option: "The 66 ms start at the first frame that shows the change, for luminance and red",
because it is the reading of the one source the 66 ms have, it fails the flicker of issue 165 at
every frame rate, it gives the same pictures the same verdict at twice the frame rate, and every
fade, dissolve and documented rebuild that passed still passes.

The rule: frame `k` has a rising transition when an earlier sample is darker by the critical
difference and no sample between the two is brighter than frame `k`. The earlier samples are the
frames at most 66 ms old, on exact time stamps, and the frame before the oldest of them. A screen
shows a frame until the next one replaces it, so that one frame more is the picture that was on
screen when the 66 ms began, and a change away from it first shows inside the 66 ms. Falling is
the mirror image. The new-extreme form of ADR 0043 stays as it was; only the oldest sample moves.

Each earlier sample is tried, so the first frame that shows the change is the frame after the
sample the difference is measured from. A rise of 19.98, 22.89, 29.41, 43.91 cd/m2 at 30 frames
per second takes three frames from its base and gains 21.02 cd/m2 in its last two, from the
22.89 before them. It counts, as a rise that starts slowly and then reaches the critical
difference within 66 ms.

| Frames per second | A change can take | The last of those frames comes | One frame more comes |
| --- | --- | --- | --- |
| 24, 25, 30 | 2 frames | 41.7, 40, 33.3 ms after the first | 83.3, 80, 66.7 ms after it |
| 50, 60 | 4 frames | 60, 50 ms | 80, 66.7 ms |
| 120 | 8 frames | 58.3 ms | 66.7 ms |
| 10, 15 | 1 frame | | 100, 66.7 ms |

The frame before the newest one is always among the earlier samples, so the rule of
[ADR 0064](0064-the-frame-before-is-always-inside-the-lookback.md) is a case of this one. This
record replaces both. A verdict no longer lists `consecutive-frames-are-always-compared`; the
reading `transition-within-66-ms`, which every verdict lists, names this record.

The rule holds under all six rule sets. The five other texts name no time: ITU-R BT.1702-3 Annex 1
Guideline 1, Ofcom Annex 1 paragraph 3, ISO 9241-391 (2014 draft) 3.1 and 5.2.1, the NHK/JBA
guideline rule 1, and WCAG 2.2, whose definition of the thresholds finds a transition "between
adjacent peaks and valleys". So step 1 of the procedure gives them the proposal's number, as
ADR 0043 did. What a reading without a time would find under those five is measured below and
left open in [issue 181](https://github.com/martinfrancois/seizurecheck/issues/181).

Red follows. The proposal words its qualifying duration for "a slow change in luminance or color"
and asks of luminance and red transition counts alike that the transitions "are of qualifying
duration". No text defines the duration of a red transition differently, and
[ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md) already gave red the
lookback of luminance. A red change over two frames at 30 frames per second counts.

The reasons for the choice, as the decision of 2026-11-16 gave them:

* The 66 ms in use are the paper's number, measured one frame differently from the paper. The
  change corrects how ADR 0043 read its own source.
* The eight videos of Trace's lists that stop agreeing scale a failing pattern to steps just
  under 0.1, and the README of those patterns says the scheme checks that alternating transitions
  are counted properly. It does not test how long a transition may take.
* The old reading failed the same pictures doubled to 60 frames per second, which no text
  supports.

### Consequences

* Good, because the flicker of issue 165 fails under all six rule sets, at 24, 25 and 30 frames
  per second and with each frame shown twice at 50 and 60.
* Good, because the rule has one part. "At most 66 ms old, or the frame before" is gone.
* Good, because the frame rates of the paper's own examples give the paper's own numbers.
* Bad, because twelve videos of Trace's lists that agreed are listed as not met. ITU-R BT.1702-3,
  Ofcom and ISO 9241-391 agree with 131 of 138 lists each where they agreed with 137, the Trace
  Center 2024 proposal with 166 of 176 where it agreed with 172. WCAG 2.3.1 stays at 48 of 52.
* Bad, because four more videos of the combined sets, which fail for luminance as listed, now
  fail for red too, where their lists pass them for red.
* Bad, because one harmless clip of the reference set gains a failing verdict: the handheld pan
  past a white car fails the Trace Center 2024 proposal, as it fails WCAG 2.3.1 already.
* Bad, because one more frame of each photometric model is kept: 21 to 31 MiB at 1920 by 1080,
  and up to 6% more instructions per frame.
* Bad, because a flicker still passes when no two frames in a row of its rises and falls gain the
  critical difference at 30 frames per second, or no four at 60. A triangle wave of 3.75 flashes
  a second between black and 31 cd/m2, with rises and falls of four frames at 30, does.
  [What a pass does not cover](../what-a-pass-does-not-cover.md) lists it.
* Bad, because a verdict can also move from fail to pass. Runs are dated by their first member
  ([ADR 0044](0044-count-runs-of-transitions-in-a-half-open-second.md)), and a change over two
  frames now starts a run. A rise from black to 31 cd/m2 over two frames, then 267 ms later
  seven changes between 31 and 200 cd/m2 in 0.8 s: the first of the seven continues the run of
  the rise, so six runs are left within a second. The video passes ITU-R BT.1702-3, Ofcom,
  WCAG 2.3.1, ISO 9241-391 and the proposal, where it failed. With the rise in one frame it
  passed before too. [What a pass does not cover](../what-a-pass-does-not-cover.md) lists the
  case, and [issue 186](https://github.com/martinfrancois/seizurecheck/issues/186) keeps it.
* Neutral, because the analysis version of every rule set rises: verdicts can differ at every
  frame rate.

### Confirmation

`crates/seizurecheck-core/tests/flash/frame_rates.rs` has
`under_the_proposal_a_rise_counts_up_to_66_ms_after_its_first_frame_and_one_frame_later_does_not` at
every frame rate,
`under_the_proposal_at_variable_frame_times_a_rise_counts_66_ms_after_its_first_frame_and_not_67` and
`the_proposals_66_ms_start_at_the_first_frame_of_the_rise_however_long_the_frame_before_was_shown`,
and the two tests below 15 frames per second. `crates/seizurecheck-core/tests/flash/slow_changes.rs` holds the
flicker of issue 165, the same pictures at twice the frame rate, the rows of Figure 8, a rise
that starts slowly, the rise before a burst that continues its run, the triangle wave, the fades,
the dissolves and the slow rise before three flashes.
`crates/seizurecheck-core/tests/flash/red.rs` has the test of a red change at every frame rate and at
variable frame times, and
`crates/seizurecheck-core/tests/flash/nhk_jba/frame_rates.rs` the ones of a run's strength and of a
scene change. `crates/seizurecheck-core/tests/flash/trace.rs` lists the twelve videos in `NOT_MET`
with the reason, the eight videos of the combined sets whose red result differs from the list in
`RED_NOT_AS_LISTED`, and pins the agreement per set.

## Pros and Cons of the Options

### The 66 ms start at the first frame that shows the change, for luminance and red

The earlier samples of a frame are the frames at most 66 ms old and the frame before the oldest
of them. Luminance transitions, red transitions and the strength of a scene change read them.

* Good, because it is what section 6.4.1 and Figure 8 of the paper describe, and the proposal's
  "time over which a single transition may take place".
* Good, because it fails every blended flicker measured below and passes every fade and dissolve.
* Good, because it needs one more frame than before at every frame rate, and no more.
* Bad, because of the twelve videos and the one clip named under the consequences.

### The 66 ms start at the last frame at the old level, as before

The earlier samples are the frames at most 66 ms old, and the frame before the newest one.

* Good, because Trace's lists agree in all but nine entries, each an error in the media.
* Bad, because a change must happen in one step at 24, 25 and 30 frames per second, where the
  source of the number says two.
* Bad, because a flicker of any swing passes with one blended frame on each side.
* Bad, because the same pictures fail at 60 frames per second and pass at 30.

### 67 ms from the last frame at the old level

The earlier samples are the frames at most 67 ms old, so two frames at 30 and 60 frames per
second reach back 66.7 ms.

* Good, because it fails the flicker of issue 165 at 30 frames per second.
* Bad, because the same flicker still passes at 24 and 25 frames per second, where two frames are
  83.3 and 80 ms.
* Bad, because the number is in no text.
* Bad, because it loses the same eight luminance videos of Trace's lists as the chosen option.

### A longer time, 100 or 200 ms

The earlier samples are the frames at most 100 or 200 ms old.

* Good, because it fails the triangle wave of 3.75 flashes a second that the chosen option
  passes.
* Bad, because the number is in no text, and row E of Figure 8, which the paper marks as no
  transition, counts.
* Bad, because a second harmless clip fails the Trace Center 2024 proposal at 100 ms and a third
  at 200 ms.
* Bad, because at 200 ms the analysis takes 2% to 16% more instructions per frame and 110 to
  158 MiB more at 1920 by 1080.

### No time limit

A transition exists once the luminance has moved by the critical difference since the last
turning point, the literal reading of WCAG's "adjacent peaks and valleys". Measured as a lookback
of 1,000 ms, the counting window.

* Good, because no flicker passes for the shape of its edges.
* Good, because no harmless clip of the reference set gains a failing verdict under the five rule
  sets other than the proposal.
* Bad, because the proposal says the opposite in its own text, so its rule set cannot follow.
* Bad, because the paper's example of a rise over 750 ms before three flashes fails all six rule
  sets, and the paper says of it that "brightness that slowly increases over 750 ms does not look
  like a flash".
* Bad, because built as a longer lookback it costs up to 47% more instructions per frame and
  918 MiB more at 1920 by 1080. A tracker of peaks and valleys with a fixed state per pixel may
  cost less; issue 181 asks for it.

### The new rule for luminance, the old one for red

Luminance transitions read the frame before the oldest frame within 66 ms, red transitions do
not.

* Good, because Trace's lists keep four videos: 133 of 138 and 168 of 176.
* Bad, because the proposal words its duration for a change "in luminance or color", so the two
  kinds would differ against the text.
* Bad, because two mechanisms would answer one question.

### The new rule under the Trace Center 2024 proposal alone

The proposal's rule set reads the paper's window. The five others keep the old rule, or drop the
time.

* Good, because each rule set would rest on its own text only.
* Bad, because the five other texts name no time at all, so the old rule has no more support
  under them than the new one, and it is the one that passes the flicker of issue 165.
* Bad, because dropping the time for them has the cost and the open questions of "No time limit".

## More Information

Measured on 2026-11-16 on the commit before this change, with the lookback of each candidate
patched in. "First frame" is the chosen option.

Agreement with Trace's lists, met of listed:

| Candidate | ITU-R, Ofcom, ISO each | WCAG | Trace 2024 |
| --- | --- | --- | --- |
| last frame at the old level, 66 ms | 137 of 138 | 48 of 52 | 172 of 176 |
| first frame, luminance only | 133 | 48 | 168 |
| 67, 100, 200, 1,000 ms, luminance only | 133 | 48 | 168 |
| first frame, luminance and red | 131 | 48 | 166 |
| 1,000 ms, luminance and red | 125 | 48 | 161 |

Every candidate loses the same eight luminance videos, all listed as passing:
`broadcast_30fps_01/f001y033`, `f005y036` and `f006l034`,
`broadcast_30fps_inf01/f003y038_f005cs035`, and `trace24_30fps_01/f003l032`, `f005y031`,
`f011l038` and `f012y035`. Each shows a failing three-level pattern with every step scaled to
just under 0.1 of the peak luminance: `l034` shows the greys 158, 177 and 194, which are 0.342,
0.440 and 0.539, where the failing `f034` shows 158, 178 and 196. Its rises and falls over two
frames are 0.197. Trace's README of the patterns, `lum_flash_patterns/rel_lum/README.md`,
describes the scheme as "various multi-step flashes where each step does/doesn't exceed luminance
threshold (checks if alternating transitions are being counted properly)". The paper's section
6.4.1 says that with PEAT "two-frame transitions fail". The lists and the paper disagree here, and
seizurecheck follows the paper, which is where the number comes from.

With red, four more go: `broadcast_30fps_combo01/f001_001p` and `f007_001p`, and
`trace24_30fps_combo01/f003_001p` and `f010_001p`, listed as passing for both kinds. Pattern
`001p` has six adjacent-sample red transitions across the sequence. It also shows
(60, 132, 132) one frame after the saturated red (139, 50, 50), 0.195 away, and two frames after
the saturated red (149, 34, 68), 0.217 away, and two frames later the saturated red (158, 5, 81),
0.237 away. Those two changes over two frames make eight run starts spanning exactly one second,
of which seven fit in a half-open second. The exact witness is in
[the timing evidence](../research/trace-timing-evidence.md#the-red-sequence).

Four videos of the combined sets keep their listed verdict and differ in the kind:
`broadcast_30fps_combo01/f006_001fl` and `f008_002fl`, and `trace24_30fps_combo01/f005_001fl` and
`f012_002fl`, are listed as failing for luminance and passing for red, and fail for both. Each
pattern has six red transitions between neighbouring frames within a second and gains a seventh
run from a change over two frames. In `001fl`, frame 31 shows (129, 107, 193), 0.194 from the
saturated red (149, 34, 68) before it and 0.201 from the saturated red (158, 5, 81) two frames
back. In `002fl`, frame 12 shows (60, 132, 132), 0.195 from the (139, 50, 50) before it and 0.237
from the (158, 5, 81) two frames back, and frame 14 the saturated red (149, 34, 68), 0.217 from
frame 12. The patterns place their near misses of 0.193 to 0.195 next to reds that differ from
frame to frame by 0.03 to 0.07, so a comparison across two frames reaches the 0.2 that the
neighbouring frames miss. `RED_NOT_AS_LISTED` in the Trace test names the eight videos whose red
result differs from the list. Two more videos with red, `f004_001fr` and `f007_001fr`, fail for
red as listed, from frame 36 where they failed from frame 40.

Trace's lists state no verdict for the NHK/JBA guideline, so its results on the broadcast videos
are pinned by a digest only. They move on the same videos: `f001y033`, `f005y036` and
`f003y038_f005cs035` fail on the strength of the relaxed tier where they passed, `f006l034`
passes with a warning of the relaxed tier, and `f001_001p`, `f007_001p`, `f006_001fl` and
`f008_002fl` fail for red where they passed.

The twelve join the errors in Trace's media that
[the page on the media](../research/trace-test-media.md) lists, to be reported to Trace once the
repository is public and martinfrancois agrees.

Cases, all at the default viewing condition on the whole frame. One verdict stands for all six
rule sets unless a cell says otherwise:

| Case | last frame | first frame | 67 ms | 100 ms | 200 ms | 1,000 ms |
| --- | --- | --- | --- | --- | --- | --- |
| greys 0, 77, 110, 77 at 30 frames per second | pass | fail | fail | fail | fail | fail |
| the same at 24 and 25 | pass | fail | pass | fail | fail | fail |
| the same pictures, each frame twice, at 60 | fail | fail | fail | fail | fail | fail |
| greys 0, 84, 119, 144, 119, 84 at 25 | pass | fail | pass | fail | fail | fail |
| Figure 8, rows C and D at 30, row D at 60 | pass | fail | fail | fail | fail | fail |
| Figure 8, row E at 30 (three steps) and at 60 (five) | pass | pass | pass | fail | fail | fail |
| triangle wave, 5 a second, 0 to 31 cd/m2, at 24 to 120 | pass | fail | fail at 30, 60 and 120 | fail | fail | fail |
| triangle wave, 3.75 a second, 0 to 31 cd/m2 | pass | pass | pass | fail from 30 on | fail | fail |
| a rise over 750 ms, then three flashes | pass, NHK/JBA fails | the same | the same | the same | the same | fail |
| fades over 1, 0.5 and 0.2 s, a chain of dissolves, at 25 to 60 | pass | pass | pass | pass | pass | pass |

NHK/JBA fails the rise before three flashes as it fails the three flashes alone. The 23 documented
rebuilds of the reference set pass under every candidate.

Cost of the analysis against all six rule sets at 1920 by 1080 and 30 frames per second on one
thread, the candidate on luminance and red: instructions per frame counted by `perf stat` over
frames 11 to 40, and the peak resident memory at 40 frames.

| Content | last frame | first frame | 100 ms | 200 ms | 1,000 ms |
| --- | --- | --- | --- | --- | --- |
| sRGB flashing, million instructions per frame | 4,701.7 | +2.5% | +5.2% | +10.9% | +46.8% |
| sRGB noise | 8,059.6 | +6.0% | +9.0% | +16.1% | +36.7% |
| SDR video, a pan | 5,939.1 | +0.5% | +0.9% | +1.9% | +6.0% |
| sRGB still picture | 1,757.3 | +0.0% | +0.1% | +0.2% | +0.7% |
| sRGB flashing, peak MiB | 624.4 | +22.0 | +43.8 | +110.4 | +630.5 |
| SDR video, a pan, peak MiB | 791.6 | +31.1 | +62.9 | +157.8 | +917.6 |

The figures at 1,000 ms are low, because 40 frames hold 30 earlier frames only at the end.

Real footage of the reference set, the flash check alone, 49 clips. 21 verdicts on harmless clips
fail before this change, the open findings of [the footage page](../reference-set/real-footage.md).

| Candidate | Failing verdicts on harmless clips | Which are new |
| --- | --- | --- |
| last frame at the old level | 21 | |
| first frame, with or without red | 22 | `car-park-portrait-25fps.mpg` under the Trace Center 2024 proposal |
| 100 ms | 23 | that one and `big-buck-bunny-fast-cuts-1080p30.mp4`, both under the proposal |
| 200 and 1,000 ms | 24 | those two and `tears-of-steel-dark-interior.mov`, all under the proposal |

No harmless clip gains a failing verdict under ITU-R BT.1702-3, Ofcom, WCAG 2.3.1, ISO 9241-391 or
the NHK/JBA guideline under any candidate. The car park clip is the handheld pan that fails WCAG
2.3.1 already, where motion counts as flashing: under the proposal it now fails from 4.32 to
4.52 s and from 4.8 to 5.08 s on 355 and 655 of 921,600 pixels.

Under the chosen option the spans of "Tears of Steel" with flashing move too. The spans at 0:08,
2:37, 5:28 and 9:27 gain a failure under the proposal. The one at 3:27 gains it under ITU-R
BT.1702-3, Ofcom and ISO 9241-391 as well, with 28.5% to 42.9% of the frame from 210.4 to 211.3 s.
The ones at 6:53 and 8:38 fail all six rule sets, where they failed WCAG 2.3.1 and the proposal.

The run that recorded the results again, with the pattern check and every rule set, gives the
same 17 verdicts as a fail where they were a pass, and no other verdict moves.
[The footage page](../reference-set/real-footage.md#changes-over-two-frames) says what the stills
of each show.

Look at this decision again when Trace answers the report of the twelve videos, when the proposal
replaces its working value, and when issue 181 is decided.
