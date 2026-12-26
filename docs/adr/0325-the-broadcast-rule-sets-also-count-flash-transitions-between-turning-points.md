---
status: accepted
date: 2026-12-01
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The broadcast rule sets also count flash transitions between turning points

Narrowed by [ADR 0530](0530-an-inversion-counts-however-long-it-takes.md): the 66 ms that rule 2 of
the NHK/JBA guideline keeps hold for scene changes and no longer for an inversion that undoes the
change before it.

Narrowed by [ADR 0500](0500-red-transitions-are-counted-a-second-time-without-starting-again.md): red transitions between turning points of the red share are counted a second time without starting the sequence again, and the larger count decides.

## Context and Problem Statement

[ADR 0194](0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md) gave
every rule set the 66 ms of the Trace Center 2024 proposal: a change counts as a transition only
when it reaches the critical difference at most 66 ms after the first frame that shows it. Only
the proposal states that time. ITU-R BT.1702-3 Annex 1 Guideline 1, Ofcom Annex 1 paragraph 3,
ISO 9241-391 (2014 draft) 3.1 and 5.2.1 and the NHK/JBA guideline rule 1 name none, and step 1 of
the [procedure](0015-four-step-procedure-for-interpretations.md) borrowed the proposal's number.
[ADR 0235](0235-wcag-luminance-transitions-follow-adjacent-extrema.md) and
[ADR 0291](0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md) dropped it for
WCAG, whose text measures a transition between neighbouring peaks and valleys.

[Issue 181](https://github.com/martinfrancois/seizurecheck/issues/181) asks what the 66 ms let
through under the other four. A triangle wave of 3.75 flashes a second between black and
31 cd/m2 passed them at every frame rate, because each change takes 133 ms. So did the rows of
Figure 8 of Jordan and Vanderheiden 2024 that rise over three frames at 30 fps, and gradual red
flashes on a curved path. [ADR 0287](0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md)
left this upper bound open.

The count limit already bounds how slow most changes can be. A run counts at the frame where its
change first reaches the critical difference from the last turning point, and a failure needs
seven run starts within one half-open second. The turning point of each run lies after that run's
start and before the next run's start. So for runs 2 to 7 the stretch from the turning point to
the frame where the change reaches the critical difference lies inside the second, and the six
stretches do not overlap: together they take less than a second, under 167 ms each on average.
The first run has no such bound. One change can also take far longer than 167 ms when the others
are fast.

Should ITU-R, Ofcom, ISO and NHK/JBA keep the 66 ms for flash transitions, count changes
between turning points as WCAG does, or both, and what about NHK/JBA's scene changes?

## Decision Drivers

* martinfrancois's priority for a choice the texts leave open, stated on 2026-11-29: "what is most
  important is that it accurately detects material that triggers seizures in epileptic people",
  "without restricting video clips unnecessarily". Missing a hazard is the worse of the two
  errors.
* The change is there to catch slow flicker, not to pass anything that fails today: martinfrancois,
  on 2026-12-02, after turning points alone passed a burst that failed with the 66 ms.
* The four texts name no time for a transition. The 66 ms have one source, which offers them as a
  first value to be refined.
* The same pictures get the same verdict at any frame rate.
* Fades, dissolves and the harmless clips of the reference set keep passing.
* One mechanism for one question: the readings WCAG already has, rather than a new one.
* A scene change under NHK/JBA rule 2 is a cut, not a flash, and Trace's scene-change set is the
  only outside check of its logic.

## Considered Options

* Either reading for flash transitions: the 66 ms and turning points, luminance and red; NHK/JBA
  scene changes keep the 66 ms
* Turning points alone for flash transitions, luminance and red; NHK/JBA scene changes keep the
  66 ms
* Turning points for flash transitions and NHK/JBA scene changes alike
* Keep the 66 ms
* A longer fixed bound of 100, 200 or 1,000 ms

## Decision Outcome

Chosen option: "Either reading for flash transitions: the 66 ms and turning points, luminance and
red; NHK/JBA scene changes keep the 66 ms", because it catches the slow flickers of issue 181
under all four rule sets, short of one the NHK/JBA relaxed tier allows, fails every frame that
failed with the 66 ms alone outside one case under NHK/JBA (below), keeps fades,
dissolves passing, adds no failing verdict on the harmless clips, and leaves Trace's scene-change set in agreement with
rule 2 under Trace's threshold. martinfrancois chose turning points on 2026-12-01 from the
measurements in
[issue 181](https://github.com/martinfrancois/seizurecheck/issues/181#issuecomment-7482740661), and on
2026-12-02 asked that a transition count when either reading finds it, once turning points alone
passed a burst that fails with the 66 ms.

Under ITU-R BT.1702-3, Ofcom Annex 1, ISO 9241-391 and the NHK/JBA guideline:

* Luminance transitions are counted twice, apart. One count reads the 66 ms of ADR 0194. The
  other reads the tracker of ADR 0235: each pixel keeps its last turning point, and a change
  counts once it reaches the critical difference from it, however long it takes. A reversal
  smaller than the critical difference keeps the turning point. The rule set's limits, its
  relaxed tier and its warning for extended flashing hold each count, frame by frame, and a frame
  fails a limit when either count breaks it. Failures of the same limit whose frames overlap or
  follow each other are one failure, with the larger flash area, and the count a result reports
  is the larger of the two at every moment. The two counts are not added: a change both readings
  find would count twice.
* A red transition is counted in the three ways WCAG counts it
  ([ADR 0280](0280-count-synchronized-single-channel-red-excursions.md), ADR 0291): sampled
  comparisons within 66 ms, excursions along one linear-light RGB component, and excursions
  between turning points of the red share, each counted apart, and the count that breaks the
  limit decides. The last two read every pixel with a transition where WCAG reads coarse blocks,
  because these rule sets count the flash area per pixel. A pixel still counts in them only
  together with the pixels whose last seven transitions have the same origins and dates.
* NHK/JBA rule 2 keeps the 66 ms. A pixel takes part in a scene change with a change of more
  than 40 cd/m2 reached within 66 ms of its first frame, as before.

The Trace Center 2024 proposal keeps its 66 ms alone, which its text states. A report names the
readings by `transitions-within-66-ms-or-between-turning-points`,
`red-transitions-run-between-turning-points` and, under NHK/JBA, `scene-change-within-66-ms`, in
place of `transition-within-66-ms`.

### Consequences

* Good, because the slow flickers of issue 181 fail ITU-R, Ofcom, ISO and NHK/JBA: the triangle
  wave of 3.75 flashes a second at 30 and 60 fps, three steps each way at 5 a second, row E of
  Figure 8, the five-step rise at 60 fps, an excursion to 20.45 cd/m2 over six frames, and two
  gradual red flashes. A sawtooth that rises over 233 ms fails ITU-R, Ofcom and ISO; NHK/JBA
  passes it under its relaxed tier, since no change of it exceeds 40 cd/m2.
* Good, because triangle waves of the same swing at three flashes a second and fewer, fades
  between black and white over 1, 0.5 and 0.2 s, and a chain of dissolves still pass at every
  frame rate.
* Good, because a rule set that counts under both readings fails exactly where one of them
  fails, and the real footage was measured under each: none of the 24 harmless clips changes a
  verdict, and every new failure falls on a documented flash event.
  `DOD_100849516-720x406-800k.mp4` fails the four between 151.78 and 152.25 s, on the three
  muzzle flashes that WCAG and the proposal fail already. The seven transitions are there with
  the 66 ms as well; the turning points add the slower pixels at the edge of the lit area, which
  take the area from under the limit to 27.5% (ITU-R, NHK/JBA) and 32.1% (Ofcom, ISO).
  `tears_of_steel_720p.mov`,
  which fails all six already, gains a failure of Ofcom and ISO at 602.0 s, among the flashes from
  594.4 to 610.8 s that WCAG and the proposal fail: seven transitions over 25.3% of the frame,
  where more than 25% fails.
* Good, because no verdict of Trace's media changes, and the pinned list of 792 verdicts stays as
  it is. Three red failures of the combined broadcast set start earlier, at frames 34 and 36,
  where the red share turns.
* Bad, because a rise over 750 ms followed by exactly three flashes fails the four. Section 6.4.1
  of the paper says such a rise does not look like a flash. Under martinfrancois's priority the
  failure is accepted.
* Good, because no frame that failed with the 66 ms alone passes. Between turning points, a slow
  rise less than a second before a burst whose first change goes the same way dates that change
  with the rise ([ADR 0263](0263-disclose-first-member-run-dating.md)), so that count finds six
  of the burst's seven changes; the count within 66 ms still finds seven and the burst fails, as
  it did before. The one exception is a time range of PQ or HLG content under NHK/JBA, where a
  pixel above 200 cd/m2 before the range now brings the numbers for HDR content, as a bullet
  below says.
* Neutral, because a failure whose frames fail under both readings takes the larger area of the
  two, and the balanced transitions of the failures it joins that share no frame, chosen to give
  the most transitions and then the most balanced ones, so that no frame counts its transitions twice. The frames that only an
  overlapped failure covers then add nothing, and each failure adds only a total that fills a
  box.
  This can leave out the interpretation that motion counts as flashing, never a verdict: the
  balanced transitions of each frame are gone once a failure is built.
* Bad, because the gradual red readings count only synchronized pixels, so a slow red flicker
  whose pixels change at different times can still pass, as under WCAG.
* Bad, because each of the four rule sets keeps more state per pixel and the analysis does more
  work per frame: up to 14% more instructions and 13% more time on the two clips measured, 412 MiB
  more memory at 1920 by 1080, and 81 bytes per pixel more on a still picture at 3840 by 2160.
  The whole forest clip at 3840 by 2160 takes 6.9 GB in place of 5.2 GB, and the 3840 by 2160
  pattern tests of
  [ADR 0302](0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md) peak at
  2.0 GB, above the 1.8 GB limit of the test analyses, which lets them run alone. The estimates
  by which the flash and pattern tests run analyses side by side grow with it, so fewer run at
  once. The figures are under More Information.
* Bad, because a time range under these rule sets is analysed from the start of the file, as one
  under WCAG is, since a turning point can lie any time before the range. Under NHK/JBA a pixel
  above 200 cd/m2 before the range and its margin now brings the numbers for HDR content to the
  range, as it does to the whole file, where
  [ADR 0211](0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md) kept the
  numbers for SDR content.
* Neutral, because the analysis versions of the four rise and the real-footage results are
  recorded again. Ofcom's results also name `leading-edge-spacing-on-synchronized-red`, its
  allowance for leading edges 360 ms apart, which the gradual red counts do not apply.
* Neutral, because the controls of ADR 0287 no longer remove the disputed transitions. A
  luminance control held one step of a fall for one more frame; it now flattens the peak of the
  disputed excursion to the frame after it. A red control gave one saturated red the colour of
  the next; the turning point of the red share still lies on the first, whose share is 0.001
  higher, so the control now gives every saturated red of the sequence the colour
  (139, 50, 50). Neither control changes a transition between neighbouring frames, and the
  dispositions of that record stand.

### Confirmation

`crates/seizurecheck-core/tests/flash/slow_changes.rs` holds the slow flickers, the triangle waves on
both sides of three flashes a second, the sawtooth, the slow rise before three flashes, the slow
rise before a burst, which fails as it did within 66 ms alone, the fades and dissolves, and
`the_nhk_jba_guideline_keeps_the_66_ms_for_scene_changes`.
`every_failure_within_the_lookback_alone_remains` in
`crates/seizurecheck-core/tests/flash/generated_digest.rs` checks on every pinned generated video that
each failure of the four, counted within 66 ms alone, lies inside a failure of the same limit.
`crates/seizurecheck-core/tests/flash/frame_rates.rs` keeps the 66 ms of the proposal at every frame
rate, with the other rule sets failing the slower rise. `crates/seizurecheck-core/tests/flash/red.rs`
checks in `gradual_kinds` that the four rule sets fail for red exactly where WCAG does on a full
frame, and holds the red 66 ms of the proposal. `crates/seizurecheck-core/tests/flash/trace.rs` holds
the controls of ADR 0287, and `crates/seizurecheck-core/tests/flash/nhk_jba/trace_scene.rs` the
agreement with Trace's scene-change set.

## Pros and Cons of the Options

### Either reading for flash transitions: the 66 ms and turning points, luminance and red; NHK/JBA scene changes keep the 66 ms

The four rule sets keep the count within 66 ms and add WCAG's readings of luminance and red
transitions, per pixel, each counted apart. NHK/JBA reads scene changes within 66 ms.

* Good, because it catches the slow flickers and leaves the harmless footage alone, as measured.
* Good, because every frame that failed with the 66 ms alone still fails.
* Good, because rule 2 with Trace's threshold of 20 cd/m2 in place of the guideline's keeps its
  agreement with all 12 lists of Trace's scene-change set.
* Bad, because each of the four reads luminance transitions twice and holds both counts against
  its limits.
* Bad, because of the 750 ms rise and the costs under the consequences.

### Turning points alone for flash transitions, luminance and red; NHK/JBA scene changes keep the 66 ms

The four rule sets take WCAG's readings of luminance and red transitions, per pixel, in place of
the 66 ms, and NHK/JBA reads scene changes from a stage of its own with the 66 ms.

* Good, because it catches the slow flickers and leaves the harmless footage alone, as measured.
* Good, because it does less work than reading both.
* Bad, because a slow rise less than a second before seven fast changes passes the four, where
  the 66 ms fail it: between turning points the rise and the burst's first change are one run,
  dated before the second.

### Turning points for flash transitions and NHK/JBA scene changes alike

The same, with scene changes measured from the turning points too.

* Good, because NHK/JBA has one reading of a transition.
* Neutral, because two of Trace's scene-change videos, `scene_30fps_0p1rl/f01f026` and `f05f024`,
  then fail rule 2, as Trace's list expects, but not for the list's reason. A change of about
  41 cd/m2 in two steps 167 ms apart counts as one scene change there. The list fails them because
  each step alone reaches Trace's threshold of 20 cd/m2.
* Bad, because `f05y027` then fails with Trace's threshold where the list passes it. Its rise of
  37 cd/m2 comes in two steps of about 18.5 cd/m2, 133 ms apart. The list does not count the two
  steps as one change.
* Bad, because a scene change is a cut, and nothing in issue 181 argues that a slow change is one.

### Keep the 66 ms

ADR 0194 as it stands.

* Good, because nothing changes and no state is added.
* Bad, because the slow flickers of issue 181 pass four rule sets whose texts state no time.

### A longer fixed bound of 100, 200 or 1,000 ms

A transition must reach the critical difference within a longer time from its first frame.

* Good, because the 750 ms rise of the paper passes with 100 or 200 ms.
* Bad, because the number is in no text, and each bound lets a slower flicker through. ADR 0194
  measured these bounds; each needs a lookback of that many frames of state.

## More Information

### Correction of 2026-12-23: what Trace's list says of the scene changes

This record first said that Trace's list passes `f01f026` and `f05f024`, and gave that as a reason
against turning points for scene changes. The list fails both
([issue 452](https://github.com/martinfrancois/seizurecheck/issues/452)). `scene_30fps_0p1rl.csv` of
[Trace's test media](../research/trace-test-media.md) has `f01f026,FALSE,FAIL`,
`f05f024,FALSE,FAIL` and `f05y027,TRUE,luminance`; the second column says whether the video passes.
The comment on issue 181 linked below has the same mistake.

The decision stands without that reason. The first point below is a reason added on 2026-12-23. The
record did not weigh it before:

* The text of rule 2 limits 「急激な場面転換」, abrupt scene changes
  ([digest](../standards/nhk-jba-2020.md#rule-2-inversions-and-scene-changes)). Turning points would
  count a change however long it takes, which the word rules out. Rule 1 has no such word for
  flashing, so the two rules can be read differently.
* The set does not ask for turning points. With the guideline's threshold of more than 40 cd/m2,
  rule 2 passes all 12 videos, also the four that the list fails, because no video has more than
  two such changes within 66 ms. With Trace's threshold it agrees with all 12 lists within 66 ms,
  and turning points break the agreement on `f05y027`.

Two limits of this reading remain:

* The guideline gives no time for "abrupt", so the 66 ms is still the Trace proposal's number and the
  report lists it as `scene-change-within-66-ms`.
* 急激な stands before the scene changes, not before the inversions of the same rule, for which the
  guideline states neither a time nor a strength. seizurecheck holds inversions to the same 66 ms, so
  the word does not support the 66 ms there. Four strong inversions a second that each take longer
  pass rule 2, and rule 1 allows six such changes.
  Whether they should is [issue 869](https://github.com/martinfrancois/seizurecheck/issues/869).

### Measurements

The measurements before the decision are in
[the comment on issue 181](https://github.com/martinfrancois/seizurecheck/issues/181#issuecomment-7482740661),
taken on an experiment at commit c42af22c that also moved NHK/JBA's scene changes to turning
points.

### Cost

The `seizurecheck` command with `--threads 4` on processors 8 to 11 of the machine of
[the performance page](../performance.md#machine), release builds of `main` at c6ae589c and of
this change, under all six rule sets, with `perf stat` counting instructions in user mode and the
task clock of the whole command. Each line is the median of three runs, main and the change in
turn, on a machine shared with other work (load 11 to 13). Figures of 2026-12-02:

| Clip | Frames | Instructions per frame, main | Change | Task clock per frame, main | Change | Peak memory, main | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `big-buck-bunny-fast-cuts-1080p30.mp4`, 1920 by 1080, SDR video | 242 | 7.84 billion | +10.8% | 592 ms | +11.6% | 1,242 MiB | 1,654 MiB |
| `tears-of-steel-street-pan.mov`, 1280 by 534, SDR video | 193 | 3.34 billion | +14.1% | 263 ms | +12.8% | 471 MiB | 606 MiB |

The instruction counts repeat to 0.02%; the task clock of single runs spread by up to 8% for one
build. `analysis_speed "all six"` at 1920 by 1080 on one thread, 40 frames minus 10 over 30, one
run each:

| Picture | Instructions per frame, main | Change | Task clock per frame, main | Change |
| --- | ---: | ---: | ---: | ---: |
| sRGB, flashing | 7.22 billion | +32.2% | 289 ms | +25.3% |
| SDR video, pan | 10.94 billion | +6.0% | 628 ms | +3.9% |
| PQ 10 bit, flashing red | 11.17 billion | +22.7% | 433 ms | +26.6% |
| sRGB, still | 2.24 billion | +2.1% | 118 ms | +18.0% |

The count within 66 ms is the work `main` does for these rule sets. The turning points, the
per-pixel counts of gradual red changes and a second set of run rings per rule set come on top.
A frame that a counting stage has counted measures its area once for each number of runs that a
rule set asks about, and every rule set that reads the stage takes it from there. Before, each
rule set measured it again, and the second state of each of the four doubled that work: against
`main` at 9ceed5bd, the change took the instructions on the two clips from +13.6% and +16.7% to
+10.6% and +13.8%, with the same reports. Two more attempts changed the instructions by less than
0.01% and were dropped: the second state leaving out the red count that the first reads too, and
the stage's own flash area kept for the rule sets.
An earlier build that read turning points in place of the 66 ms cost 4.3% and 6.2% more
instructions and 10.8% and 7.4% more time on the two clips, and 146 MiB more memory at 1920 by
1080; a profile of it put the added cycles in the luminance extrema (1.0% to 3.0%), the red share
(1.3% to 2.6%) and the single-component legs (1.3% to 2.4%).

### Memory

The same builds. At 3840 by 2160 the whole forest clip of Big Buck Bunny, 386 frames of SDR video
at 60 frames per second, with the command above, peaked at 5,242 MiB on `main` and 6,887 MiB with
this change, with 8.9% more instructions. `analysis_speed "all six" --size 2160p` on four threads,
10 frames:

| Picture | Peak memory, main | Change |
| --- | ---: | ---: |
| sRGB, still | 1,572 MiB | 1,706 MiB |
| sRGB, flashing | 2,916 MiB | 3,834 MiB |
| PQ 10 bit, flashing red | 3,804 MiB | 4,824 MiB |
| SDR video, noise | 4,408 MiB | 6,069 MiB |
| SDR video, flashing red | 4,597 MiB | 7,112 MiB |

The pattern tests `uhd-period-6` and `uhd-period-8`, analysed as `tests/pattern/support.rs` does
on four threads with `MALLOC_MMAP_THRESHOLD_=131072` as `cargo test` sets it, by the measuring
program of ADR 0302, peaked at 1,149,512 and 1,374,936 kB on `main` and at 1,733,944 and
1,959,928 kB with this change. Their frames are still, so no run ring fills. The allocations of
1 MiB and more of `uhd-period-8`, logged with the function that made them, add 81 bytes per
pixel, which by their sizes are:

| Part | Bytes per pixel |
| --- | ---: |
| Turning points of luminance, two detection stages of 12 bytes | 24 |
| Gradual red, the leg of a single component | 12 |
| Gradual red, the red share | 28 |
| Transitions of four more detection stages, 1 byte each | 4 |
| The luminance each transition of the turning-point stage of NHK/JBA is measured from | 4 |
| NHK/JBA's relaxed tier in the second state | 9 |
| Total | 81 |

At 1920 by 1080, 30 frames at 30 frames per second on four threads, an analysis under the four
rule sets with their pattern rules peaked at 843,356 kB on `main` and 1,598,380 kB with this
change on red flashes of SDR video, and at 605,412 and 952,016 kB on those of sRGB content; all
six at 1,246,264 and 1,890,248 kB. The pattern tests therefore run one such analysis at a time
under 1.8 GB, not two, and the flash tests estimate 70 bytes per pixel more for each rule set
that counts under either reading.
[Issue 395](https://github.com/martinfrancois/seizurecheck/issues/395) collects what could take the
memory back.

