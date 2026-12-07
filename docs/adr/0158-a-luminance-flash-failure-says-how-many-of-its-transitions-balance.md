---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A luminance flash failure says how many of its transitions balance

Narrowed by [ADR 0166](0166-report-sentences-name-an-interpretation-by-its-reading.md): the words
of `motion-counts-as-flashing` also name areas that flash in opposite directions and say that the
verdict is a fail either way, and the HTML report points at its own still frames.

Narrowed by
[ADR 0289](0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md):
the words also say that a failure from motion alone may be a false alarm and that the flashing is
real where an area lights up and goes dark in place, and the summary's line for the failure names
both outcomes in one clause.

## Context and Problem Statement

seizurecheck counts the transitions of every pixel, so fast motion can fail a video that does not
flash ([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)). Two readings that were
to take motion out of the count were measured and not adopted
([ADR 0140](0140-motion-stays-in-the-flash-count.md),
[ADR 0156](0156-a-shift-test-with-a-return-test-is-not-adopted-either.md)). Step 4 of the
[four-step procedure](0015-four-step-procedure-for-interpretations.md) asks that a report says so
where an open reading may affect a verdict. Until now it did not: the harmless street pan clip
failed ITU-R, Ofcom and ISO with no interpretation named
([issue 72](https://github.com/martinfrancois/seizurecheck/issues/72)).

seizurecheck can't tell which failures come from motion. Where a picture moves, about as many pixels
turn brighter as darker in the same frame, close to each other; where an area flashes, its pixels
turn one way at once. That is cheap to measure. Which sign does a failure carry, from which value
does the report name the interpretation, and what may the words claim?

## Decision Drivers

* The note must never change a verdict, a failure, an area or a count
  ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)). seizurecheck never calls a video
  safe, and the words must not say that a failure is motion.
* A note on a real flash in a moving picture is true and changes nothing. No note on a pan is the
  miss that matters, because the reader then has no reason to look at the still frames.
* The numbers must be the same on every platform and every number of threads
  ([ADR 0053](0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md),
  [ADR 0124](0124-work-on-a-frame-runs-in-bands-of-16-rows.md)).
* A few percent of time at most.

## Considered Options

* A sign in boxes, named from one eighth, with a floor of one box
* The same sign, named from one third
* The same sign, named from one half
* A note on every failure for luminance flashes
* The balance of all transitions of the frame
* The balance of the newest run of each pixel over the limit

## Decision Outcome

Chosen option: "A sign in boxes, named from one eighth, with a floor of one box", because one
eighth lies in the widest gap measured, between flashes on a picture that does not move and every
failure on harmless motion, and errs towards the note, where the other limits leave harmless
motion without one.

The sign, per failure for luminance flashes:

* At each frame of the failure, take the pixels of its flash area, the pixels with more runs in
  the counting window than the flash limit allows, on the whole frame and before any window, that
  have an admitted transition at that frame.
* Count their rising and falling transitions in boxes of 128 pixels a side at 1920 by 1080, scaled
  with the frame and rounded down like a window under the default viewing condition
  ([ADR 0049](0049-flash-area-windows-scale-with-the-frame.md)), on a fixed grid from the top left
  corner. A stated screen does not change the box: it is no part of the viewer's vision. 128
  pixels and the balance limit below are the box and the limit that ADR 0140 and ADR 0156
  measured with.
* A box balances when `4 * |rising - falling| <= rising + falling`. Its transitions are then
  balanced.
* The sign is two whole numbers summed over the failure's frames, the transitions and the
  balanced ones. The JSON report gives both and their share in `balanced_transitions`, schema
  2.2 ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)).
* A failure with fewer transitions than a box has pixels has no sign. The share says how
  transitions lie in boxes; of 4 pixels, 3 balanced would name the interpretation on nothing. The
  floor is the box, so there is no second number to keep in step with it. It holds for every rule
  set. In practice only the Trace Center 2024 proposal has such failures, because it applies its
  area limit to each transition and fails when any pixel then exceeds the count, so its pixels
  over the limit can be a handful while every other rule set needs a quarter of a frame or of a
  window.
* From one eighth of the transitions balanced, the failure names the interpretation
  `motion-counts-as-flashing`, which points at ADR 0140, and its rule set's result lists it.

`rests_on_interpretation` stays false on such a failure: seizurecheck does not know whether the video
would pass under a reading without motion.

Red flash failures get no sign. A red flash is a change of colour, and the boxes count rising and
falling luminance. What a balance of red transitions means was not measured. Scene changes get
none either: a scene change is a change of the whole frame, not a flash area.

The words. On the failure in the HTML report: "61% of the transitions of this failure are
balanced", rounded down to a tenth of a percent. The summary prints the words of the
interpretation far below a failure's line, so on that line it adds "and seizurecheck counts them as
flashing whatever makes them". The interpretation says what that means and claims nothing about
the cause: "Transitions are balanced where about as many pixels turned brighter as darker in
the same frame. Motion makes such transitions, and so do lights that are lit in turn and noise.
seizurecheck counts all of them as flashing. The still frames of the HTML report show which it is."
Lights that are lit in turn and noise balance in full or for the most part, as ADR 0140's
acceptance cases showed; the tests below show it on generated frames.

### What was measured

A release build of the branch on the reference footage's public clips and the flashing files
(`cargo xtask real-footage` lists them), against every rule set, with the street pan clip and the
other harmless clips of [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37). Share per
failure for luminance flashes, failures without a sign apart, rounded down to a tenth as the
reports give it.

| Content | Share |
| --- | --- |
| Lightning, two files, and two storm excerpts, every rule set | 0.0% |
| Stroboscope file from 5.2 s, every rule set | 0.2% to 5.6% |
| Night-vision file, muzzle flashes | 0.0% (WCAG and Trace, 151.7 s) |
| Hologram at 308 s of Tears of Steel, a flash on a moving picture | 0.0% (Trace), 15.0% (WCAG), 27.6% to 29.3% (ITU-R, Ofcom, ISO, NHK/JBA) |
| Gunfire from 465 s to 500 s of Tears of Steel | 0.0% to 58.1% |
| Stroboscope file, the two LED flashes on the moving arm, WCAG | 52.3% and 57.9% |
| Credits crawl clip | 98.4% to 99.2% |
| Street pan clip | 40.4% (Trace), 45.9% (NHK/JBA), 50.6% (ITU-R), 56.6% (Ofcom, ISO), 62.8% (WCAG) |
| Car park clip, WCAG | 41.8% to 70.4% |
| Sea waves clip, WCAG | 83.3% |
| Dark interior clip, WCAG | 50.8% and 74.3% |
| Meadow clip, WCAG and Trace | 27.7% to 71.0% |
| Fade-to-black clip, the bow and arrow before the fade, WCAG | 28.6% and 44.5% |
| Tears of Steel, panel move at 48 s, tracking shot at 272 s, end of the pan at 283.5 s | 32.5% to 81.2% |
| Tears of Steel, the credits from 652 s to 697 s | 98.0% to 99.2% |

The floor took the sign from 4 failures of the harmless clips, all under the Trace proposal, with
flash areas of 143 to 2,029 pixels: the meadow clip at 2.88 s, the fade-to-black clip at 1.73 s
and 3.33 s and the panel move at 10.04 s of its excerpt. Of the flashing files it took the sign
from a Trace failure of 4 pixels in the lightning file and one of a single pixel in the fight. In
the whole of Tears of Steel it took the sign from 9 of 130 failures for luminance flashes: 6 under
the Trace proposal with areas of 214 to 3,496 pixels, and 3 under WCAG 2.3.1 at 53.38 s, 54.62 s
and 451.46 s. Each of those 3 lasts a single frame and has an area of about 9,700 pixels, 25.0%
to 25.6% of a window against the limit of 25% and 1.4% of the frame, of which fewer pixels change
at that frame than a box holds. A box holds 16,384 pixels at 1920 by 1080 and 7,225 at 1280 by 720.

So flashes on a picture that does not move reach at most 5.6%, and every failure of harmless
motion with a sign starts at 27.7%. One eighth, 12.5%, lies between the two with about a factor of
two to each side.

### What the limit does not separate

One eighth is no line between motion and flashing, and the words say so. Flashes on a moving
picture lie on both sides of it: the hologram under the Trace proposal has 0.0% and under Ofcom
and ISO 29.3%, gunfire in the fight has 0.0% to 58.1%. Both are named under most rule sets although
they flash. So are the LED flashes: the arm moves while the LED flashes, and its pixels are over
the limit too and outnumber the LED's. Other failures of Tears of Steel under WCAG and the Trace
proposal, not judged from frames, lie from 0.0% to 98%.

The limits not taken leave harmless motion without a note. At one third: the meadow at 27.7%
(Trace), the fade-to-black clip at 28.6% (WCAG) and the panel move at 32.5% (Trace). At one half,
as well: the street pan under NHK/JBA and the Trace proposal (45.9%, 40.4%), which
[issue 72](https://github.com/martinfrancois/seizurecheck/issues/72) names, the fade-to-black clip at
44.5%, the car park at 41.8%, the panel move under WCAG at 44.7% and the tracking shot under the
Trace proposal at 48.6%.

martinfrancois may revisit the number. It changes which failures name the interpretation, and no
verdict.

### No result of the analysis changes

The numbers are measured next to the flash area and read by nothing that decides a failure.
[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md) has two rules that apply. The
analysis version of a rule set goes up with a change that could alter a verdict under it, and
the glossary defines the version the same way. This change can't, so no analysis version goes up.
The tool version covers the JSON format, so the new field goes out with the next release of the
tool, and the schema goes to 2.2 by
[ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md).

ADR 0032 also has CI pin a fingerprint of the results, and a change of the fingerprint without a
new version fails the build. The fingerprints hold more than verdicts: they hold the list of
interpretations of each result. That check fired here, as it should, and the case it found is one
the version rule does not cover: a list that changes while no verdict can. Three pinned digests
were checked:

* The digests of the results on Trace's test media in
  `crates/seizurecheck-core/tests/flash/result_digest.rs` keep their values: no failure there names the
  interpretation.
* The digests of the generated videos in `generated_digest.rs` cover the list of interpretations
  of each result, and the noise and the moving squares of those videos name the new one. With
  `motion-counts-as-flashing` left out of the digested text, every pinned digest kept its value,
  so the list is all that changed. The new digests are pinned and the versions stay, and
  `docs/agents/rust-style.md` now says that such a change keeps the versions and has to show the
  old digests hold without the new interpretation.
* The digest of the smoke test in `xtask/src/smoke.rs` covers the whole JSON report, and its
  comment asks for a new digest when the report gains a field. With `balanced_transitions` left
  out and `schema_version` set back to 2.1, the report gives the digest pinned before, so the new
  field and the schema version are all that changed. Its 16 luminance flash failures carry
  balanced transitions and none names the interpretation.

### Time

Release builds of the main branch the change started from and of the change, each run three
times on two files at 1920 by 1080, in turn, on a machine with a load average of 35 to 60 from
other work. The processor time is the better measure there; the wall time spread by a factor of
two.

| File | Processor time without | Processor time with | Medians |
| --- | --- | --- | --- |
| Stroboscope file, fails for seconds | 770 s to 966 s | 838 s to 882 s | 865 s and 879 s, 1.6% more |
| Fast cuts, no failure | 129 s to 164 s | 134 s to 160 s | 133 s and 135 s, 1.6% more |

The medians differ by less than the runs of one build spread, so these runs can't resolve the
cost. A quiet machine would be needed to give it a number.

### Consequences

* Good, because the street pan, the credits crawl and every other harmless clip that fails now
  name the reading their failure may come from, with a number a reader can check.
* Good, because the note claims nothing it can't back: it states a measurement and sends the
  reader to the still frames.
* Bad, because real flashes in a moving picture carry the note too, and a reader who skips the
  words may take it for "this is motion".
* Bad, because a failure with fewer transitions than a box has pixels carries no note even when it
  comes from motion.
* Neutral, because the counting stage of luminance flashes makes one more pass over the
  transitions of each frame that has a pixel over the limit.

### Confirmation

* The tests in `crates/seizurecheck-core/tests/flash/balanced_transitions.rs`: a flash of the whole
  frame has none of its transitions balanced and names nothing; lights in two groups lit in turn
  balance in full and are named under all six rule sets; a pan across a texture and new noise
  balance for the most part; a box at the balance limit and one past it; a failure at one eighth
  and one transition under it; the floor at 16,384 transitions and at 16,383; the same numbers on
  1, 2, 3 and 16 threads; red flashes and scene changes without a sign.
* `a_range_adds_up_the_balanced_transitions_of_its_own_frames` in `time_range.rs`.
* `BalancedTransitions::name_the_interpretation` and `NAMED_FROM` in
  `crates/seizurecheck-core/src/flash/balance.rs` hold the limit, `Boxes::at_least_a_box` the
  floor.
* The digest tests above pass with the new digests. Before they were pinned, the generated
  videos were checked to give the old digests with the interpretation left out of the digested
  text, and the smoke report with the field left out and schema 2.1.

## Pros and Cons of the Options

### A sign in boxes, named from one eighth, with a floor of one box

The two numbers above per failure, and the interpretation named from one eighth of the
transitions balanced, for a failure with at least as many transitions as a box has pixels.

* Good, because every harmless clip that fails with a sign is named, and no flash on a picture
  that does not move is.
* Good, because it is one constant, compared in whole numbers.
* Bad, because flashes on a moving picture are named under most rule sets.

### The same sign, named from one third

The sign as above, with the interpretation from a third of the transitions on.

* Good, because the hologram, at up to 29.3%, would not be named.
* Bad, because the meadow at 27.7%, the fade-to-black clip at 28.6% and the panel move at 32.5%
  would not be named either, and gunfire in the fight is named at 33.4% and 35.3% all the
  same.

### The same sign, named from one half

The sign as above, with the interpretation from half of the transitions on. The first plan of
[issue 72](https://github.com/martinfrancois/seizurecheck/issues/72).

* Good, because the words then say what most of a failure's transitions are.
* Bad, because the street pan clip, which the issue names, would carry no note under NHK/JBA
  and the Trace proposal (45.9%, 40.4%), nor the car park at 41.8% and the tracking shot under
  the Trace proposal at 48.6%.

### A note on every failure for luminance flashes

The interpretation on every failure, with no measurement.

* Good, because it costs nothing and can't be wrong in its place.
* Bad, because it says the same of the lightning and of the credits crawl, so a reader learns
  nothing from it on either.

### The balance of all transitions of the frame

Count the transitions of every pixel of the frame in the boxes, not only those of the flash area.

* Good, because it needs no view of the run rings.
* Bad, because motion elsewhere in the frame decides the share of a flash: the LED flashes had
  76.5% and 67.6% in a prototype, against 52.3% and 57.9% with the flash area.

### The balance of the newest run of each pixel over the limit

Hold the direction of the newest run of each pixel of the flash area against the others in its
box, whatever frame that run began at.

* Good, because it reads one place of the rings per pixel.
* Bad, because runs of different frames balance by chance: the credits crawl had 2% in a
  prototype, against 99% with the transitions of each frame.

## More Information

The measurements were taken with a release build of the pull request that implements this record,
on top of the one of [ADR 0157](0157-a-pixels-last-direction-expires-after-the-counting-window.md),
on the clips that `cargo xtask real-footage` downloads, under the default viewing condition. The
prototypes of the options not taken ran on the main branch of 2026-11-14.
