---
status: accepted
date: 2026-11-29
decision-makers: ["implementing coding agent; martinfrancois delegated the call where the texts leave a choice open and can overrule it, and accepted all eight dispositions on 2026-12-01"]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# The eight broadcast Trace videos keep their measured failures

Narrowed by [ADR 0325](0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md): the three rule sets count
transitions between turning points, so the controls change what the turning points see. A
luminance control flattens the peak of the disputed excursion, and a red control gives every
saturated red the colour (139, 50, 50). The dispositions stand.

Narrowed by [ADR 0351](0351-the-iso-rule-set-follows-the-published-2016-text.md): the ISO rule set follows the published ISO 9241-391:2016,
whose clauses for these videos hold the same numbers as the 2014 draft, and its verdicts are no
longer provisional.

## Context and Problem Statement

[Issue 181](https://github.com/martinfrancois/seizurecheck/issues/181) and
[issue 245](https://github.com/martinfrancois/seizurecheck/issues/245) left eight of the Trace Center's
30 fps videos for the broadcast rule sets without a reviewed disposition. The lists pass six of
them, and seizurecheck fails those six under ITU-R BT.1702-3, Ofcom Annex 1 and the provisional
ISO 9241-391. The lists fail the other two for luminance flashes only, and seizurecheck adds a red
flash failure. That is 24 comparisons.

[ADR 0266](0266-resolve-six-trace-timing-disagreements-from-source-evidence.md) and
[ADR 0268](0268-resolve-two-trace-kind-disagreements-with-endpoint-controls.md) settled the same
temporal patterns under the Trace Center 2024 proposal, whose text states a duration of 66 ms.
The three broadcast texts state no duration. Two readings of them give different answers here:

* Neighbouring frames only. A change counts when two frames next to each other differ by the
  critical difference. The eight listed results follow from this reading.
* The applied reading. A change counts when a pixel reaches the critical difference at most 66 ms
  after the first frame that shows the change, which at 30 fps allows two frames
  ([ADR 0194](0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)).

Do the broadcast rule sets compare neighbouring frames only? The eight dispositions turn on that
question alone. Whether a change that takes longer than 66 ms also counts under these rule sets
is the other half of issue 181. It stays open there, and no answer to it moves these eight
videos: ADR 0194 measured bounds of 67, 100, 200 and 1,000 ms, and each fails the same luminance
videos.

## Decision Drivers

* The text of a standard decides before any tool or list
  ([ADR 0008](0008-standards-text-decides-over-harding.md)).
* martinfrancois's priority for a choice the texts leave open, stated on 2026-11-29: "what is most
  important is that it accurately detects material that triggers seizures in epileptic people",
  "without restricting video clips unnecessarily". Missing a hazard is the worse of the two
  errors.
* Original expectations stay as published, and an uncertain interpretation needs a source-backed
  decision for each affected rule set
  ([ADR 0256](0256-evidence-backed-reference-acceptance.md)).
* A report says where a failure rests on a named reading
  ([ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md)).

## Considered Options

* Reject the reading of neighbouring frames and accept the eight dispositions
* Compare neighbouring frames only under the three broadcast rule sets
* Read Ofcom's nine frames as frames of the video
* Leave the eight videos undecided until a publisher answers

## Decision Outcome

Chosen option: "Reject the reading of neighbouring frames and accept the eight dispositions",
because the listed results follow from a choice made when the patterns were built, and the rule
texts do not make that choice. No verdict, analysis version or pinned digest changes. The
sources, numbers and event traces are in
[the broadcast evidence](../research/trace-broadcast-evidence.md).

The decision per video and rule set, with what carries it:

| Video | Kind | ITU-R BT.1702-3 | Ofcom Annex 1 | ISO 9241-391, provisional |
| --- | --- | --- | --- | --- |
| `broadcast_30fps_01/f001y033` | luminance | fail kept, on the text | fail kept, on the text and the 50 Hz frames | fail kept, on the draft text |
| `broadcast_30fps_01/f005y036` | luminance | the same | the same | the same |
| `broadcast_30fps_01/f006l034` | luminance | the same | the same | the same |
| `broadcast_30fps_inf01/f003y038_f005cs035` | luminance | the same | the same | the same |
| `broadcast_30fps_combo01/f001_001p` | red | fail kept, the text defines neither the red nor a distance, and the priority decides | the same | fail kept, the draft leaves the choice open and the priority decides |
| `broadcast_30fps_combo01/f007_001p` | red | the same | the same | the same |
| `broadcast_30fps_combo01/f006_001fl` | red, beside the listed luminance failure | the same | the same | the same |
| `broadcast_30fps_combo01/f008_002fl` | red, beside the listed luminance failure | the same | the same | the same |

### How the lists were made

The Trace repositories hold no analysis tool. Each temporal pattern is built by hand, and the
upstream README of the luminance patterns says what its letter means. An `l` pattern is to "pass
luminance threshold (0.1 RL)", and a `y` pattern has "only one flash in the sequence below
threshold". The multi-step patterns are "flashes where each step does/doesn't exceed luminance
threshold". The threshold is held against each step between neighbouring frames: every excursion
of `l034` above its background peaks at 0.198 of the peak luminance, twice the 0.1. Each of the
eight definitions carries the same expected result for all five rule sets. So the lists apply one
rule of construction to every rule set. They do not derive it from each rule's text.

### Luminance flashes, twelve comparisons

ITU-R BT.1702-3 Annex 1 Guideline 1 and Ofcom Annex 1 paragraph 3 define a flash as a pair of
opposing changes and set its size as a difference of 20 cd/m2 or more between the darker and the
brighter image. The 2014 ISO draft does the same in clauses 3.1 and 5.2.1, and its example flow
charts in clause 6.2 name no sampling step. None of the three limits the comparison to frames
next to each other. In `l034`, the third excursion rises from 68.4 to 107.9 cd/m2 and returns.
The brighter image is 39.5 cd/m2 above the darker one, twice the critical difference. The reading
of neighbouring frames counts no transition for it, because each of its four steps is 19.55 or
19.96 cd/m2.

The authors of the lists do not claim otherwise. Jordan and Vanderheiden 2024, section 6.4.1,
write that "No guidelines specify the timeframe over which a flash transition may occur" and that
multi-frame transitions "would not be caught by algorithms that only looked at luminance
differences between adjacent frames". They report that in PEAT, which runs an earlier Harding FPA
engine, "two-frame transitions fail and three-frame transitions do not". Jordan 2025 names the
number of frames a transition may take as a point the standards leave open.

The luminance on the screen points the same way. The disputed excursion of `y033` rises 38.69
cd/m2 in one frame and falls over two frames in steps of 19.55 and 19.14. The excursion before
it, which the lists count as a flash, rises over two frames in steps of 20.10 and 20.82 and falls
40.92 in one frame. The reading of neighbouring frames counts the rise in steps of 20.10 and
20.82 and does not count the fall in steps of 19.55 and 19.14, because only the first pair
reaches 20 cd/m2 in a single step. Summed over its frames, the disputed excursion holds 95% of
the luminance above the background that the counted one holds. The four excursions of `l034` have
the same peak, and the reading of neighbouring frames counts one transition for each of three of
them and none for the fourth. No source measures people with photosensitive epilepsy on a change
over two frames against a change within one, and the 2024 paper says that no such data exists.
With nearly the same luminance on the screen, a reading that counts a change of 40.9 cd/m2 over
two frames and leaves out one of 38.7 cd/m2 over two frames misses a flash that the texts
describe.

This argument speaks against the reading of neighbouring frames. It does not show that 66 ms is
the right upper bound. The paper proposes 66 ms "As an initial working value", and a reading
without a bound counts these excursions too.

The ISO verdicts stay provisional. The decision for ISO rests on the 2014 draft, because nobody
on the project has read the published text.

### Ofcom's nine frames

Under Ofcom the luminance failures of the four luminance videos, and the listed luminance
failures of the two `fl` videos, rest on `nine-frames-are-360-ms` alone: they would go if the
allowance for leading edges "separated by 9 frames or more" meant nine
frames of a 30 fps video. seizurecheck reads the nine frames as 360 ms
([ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md)). Three facts
support a reading as a time. The first edition of the ITU-R text, BT.1702-0 of 2005, has the same
sentence with "nine frames or more" for a 50 Hz environment and "ten frames or more" for a 60 Hz
one. Ofcom's Annex 1 describes European television, refreshed 50 times a second, in paragraph 2.
And the Trace lists themselves fail eight videos of these sets for luminance flashes whose leading
edges are all nine frames or more apart, two of the eight videos of this record among them, so the
lists do not apply a nine-frame allowance at 30 fps either.

The 60 Hz number of the ITU-R text, ten frames or 334 ms, is a second reading as a time. It gives
the same result on these videos. Each has a pair of leading edges nine frames or fewer apart,
300 ms, and four leading edges within 29 frames.

### Red flashes, twelve comparisons

In four of the videos two saturated reds follow each other, next to a colour that is less than
0.2 from the nearer red (0.193 to 0.195) and more than 0.2 from the other (0.201 to 0.237), on
the CIE 1976 u'v' diagram.

ITU-R and Ofcom say that a transition to or from a saturated red is potentially harmful. They
define neither the saturated red nor a distance. seizurecheck takes both from ISO
([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)), and a report says on each
of these failures that it rests on `red-flash-by-the-iso-definition`: without the borrowed
definition these two rule sets have no red check. With it, the question is the one ISO leaves
open. The two texts add one point. They state no distance, so nothing in them supports holding a
distance against each step between neighbouring frames, which is where the listed passes come
from.

Clause 5.2.3 of the ISO draft asks for a change between a saturated red and a colour more than
0.2 away and states no duration and no sampling. So for red the texts leave the choice open
under all three rule sets, and the evidence is thinner than for luminance. Nothing was found on
whether a change of colour through a second red acts like one step. The distance of 0.2 itself
has little evidence behind it. The margins are small: the reds have a red share of 0.802 or
0.803 against the 0.8 of the definition, and the distance is 0.2014 against 0.2 in `001fl`. The
upstream README states the intent, "delta u'v' just less than 0.2 for at least one flash". So
for red martinfrancois's priority decides: seizurecheck keeps one reading of a transition for
luminance and red ([ADR 0043](0043-a-transition-reaches-the-critical-difference-within-66-ms.md))
and does not pass a sequence that reaches a colour more than 0.2 from a saturated red within two
frames. This is the part of the record martinfrancois is most likely to want to look at again.

### What a report says

Each of the 24 failing results lists `transition-within-66-ms` among the interpretations whose
lenient reading seizurecheck does not evaluate, with the sentence that the failure can still rest on
one of them. Every flash failure carries that sentence. The Ofcom luminance failures say that
they rest on `nine-frames-are-360-ms` alone, and the ITU-R and Ofcom red failures that they rest
on `red-flash-by-the-iso-definition`. So a user sees every reading this record discusses, by
name. The report does not state that one of these failures would go under the reading of
neighbouring frames, because seizurecheck does not run that reading.
[Issue 94](https://github.com/martinfrancois/seizurecheck/issues/94) holds that second run. The
disclosure is not what this record rests on. The sections above are.

This is a project decision by the implementing agent under martinfrancois's delegation, not a ruling
by the ITU, Ofcom, ISO or the Trace Center. It gives every Trace disagreement a decision record
and leaves the original lists and the literal agreement totals as they are.

On 2026-12-01 martinfrancois was asked whether to keep the eight measured failures, to keep the
luminance ones and look at red again, or to follow the lists. He chose to keep all eight.

### Consequences

* Good, because a flash that takes two frames to rise or fall at 30 fps still fails, as it does
  when the same luminance changes within one frame.
* Good, because every disagreement of the reference gate has a decision record with source
  evidence and a regression test.
* Bad, because 24 published expectations still disagree with seizurecheck, and a reader has to follow
  the evidence to see why.
* Bad, because the twelve red comparisons rest on thinner evidence than the twelve luminance
  comparisons, and on martinfrancois's priority.
* Neutral, because the upper bound of 66 ms stays as open as it was. Issue 181 holds it.
* Neutral, because no detector code, verdict, analysis version or digest changes.

### Confirmation

`the_eight_broadcast_trace_dispositions_keep_the_listed_results_beside_the_measured_failures` in
`crates/seizurecheck-core/tests/flash/trace.rs` checks, for each video under the three rule sets, the
listed result, the measured failure with its kind, first frame and seven transitions, the
interpretations the failure rests on, and that it names `transition-within-66-ms` among the
readings seizurecheck does not evaluate.
`the_eight_broadcast_trace_dispositions_agree_with_their_lists_without_one_two_frame_change`
changes one source row of each video in memory. Without that one change over two frames the
disputed kind of flash stays within the limit of six transitions under both readings, and seizurecheck
gives the listed result: no flash failure for the six videos, and the listed luminance flash
failure alone for the two `fl` videos. The luminance controls slow a fall to 67 ms, so they rest on
the 66 ms of the applied reading. A decision of issue 181 that counts slower changes under these
rule sets changes the controls and leaves the dispositions. The controls of ADR 0194 and ADR 0157
stay as they are: `slow_changes::a_flicker_with_one_blended_frame_on_each_side_fails`,
`slow_changes::only_the_proposal_leaves_out_the_three_step_rise_at_30_frames_per_second`,
`red::under_the_proposal_a_red_transition_counts_up_to_66_ms_after_its_first_frame_and_one_frame_later_does_not` and
`pacing::at_30_frames_per_second_the_count_decides_between_9_and_10_frames`.

Reopen this record when a publisher of one of the three texts states that only neighbouring
frames are compared, or when a current Harding FPA run passes the six videos. The evidence page
holds the questions to send.

## Pros and Cons of the Options

### Reject the reading of neighbouring frames and accept the eight dispositions

The three broadcast rule sets keep the transition of ADR 0194, and the ledger records the eight
videos as accepted disagreements with their evidence.

* Good, because it follows the words of the three texts on luminance, which compare the darker
  image with the brighter one.
* Good, because a change of about twice the critical difference over two frames counts whether
  or not one of its steps reaches 20 cd/m2 alone.
* Good, because it agrees with what the paper reports of PEAT.
* Bad, because the lists keep 24 answers seizurecheck does not give.

### Compare neighbouring frames only under the three broadcast rule sets

ITU-R, Ofcom and ISO would count a change only when two frames next to each other differ by the
critical difference, as the lists were built.

* Good, because the 24 comparisons would agree.
* Bad, because an excursion of 39.5 cd/m2 would then be no flash when each of its steps stays just
  under 20 cd/m2, which no text says.
* Bad, because the same flash rendered at 60 fps, with one more picture inside each change, would
  pass. The verdict would follow the frame rate of the file and not the luminance.
* Bad, because it turns failures that tests pin into passes.

### Read Ofcom's nine frames as frames of the video

Under Ofcom, flashes whose leading edges are nine frames of the file apart would be acceptable,
which is 300 ms at 30 fps.

* Good, because the four videos listed as passing for luminance flashes would pass Ofcom.
* Bad, because the luminance failures of the two `fl` videos would go too, and their lists state
  them.
* Bad, because the sentence it comes from says ten frames for 60 Hz in BT.1702-0.
* Bad, because ITU-R and ISO would still disagree with the lists.

### Leave the eight videos undecided until a publisher answers

The ledger would keep the 24 comparisons unresolved, and the reference gate would stay open until
the ITU-R, Ofcom or ISO states how a change is sampled.

* Good, because a publisher's answer would end the question for its text.
* Good, because the red comparisons would not rest on a priority.
* Bad, because the flash sentences date from 2001 and 2005 and carry no such statement, nobody
  has asked the publishers yet, and for luminance the evidence already separates the two readings.

## More Information

Sources: [ITU-R BT.1702-3](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-3-202311-I!!PDF-E.pdf),
Annex 1, Guideline 1;
[ITU-R BT.1702-0](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1702-0-200502-I!!PDF-E.pdf),
Appendix 1;
[Ofcom guidance](https://www.ofcom.org.uk/siteassets/resources/documents/tv-radio-and-on-demand/broadcast-guidance/programme-guidance/broadcast-code-guidance/section-2-guidance-notes.pdf),
Annex 1, paragraphs 2 and 3; the 2014 ISO draft, clauses 3.1, 5.2.1, 5.2.3 and 6.2, restated and
not quoted; [Jordan and Vanderheiden 2024](https://doi.org/10.1145/3694790), section 6.4.1;
[Jordan 2025](https://doi.org/10.1007/978-3-031-93848-1_7), sections 3.2 and 3.4; and the pattern
READMEs of the upstream Trace media. No standards extract is stored in the repository.
