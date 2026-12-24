# A flash that moves

Measured on 2026-12-23 for [issue 300](https://github.com/martinfrancois/seizurecheck/issues/300), on
seizurecheck at `0af6333f`. A patch over 30% of the frame that flashes 7.5 times a second fails where it
stands still and passes when it moves, because no pixel sees enough of its flashes. The eight
motion attempts, up to the [eighth](motion-eighth-attempt.md), asked how motion could stop causing failures. The
[fourth](motion-fourth-attempt.md) also tried a count on regions for a moving flash. This page compares four ways
to make a moving flash fail.

What came out:

- The rule texts limit the area that changes at the same time and how often it changes. None of the six says
  that each change must hit the same place.
- **The frames of issue 300 should fail.** A flashing patch and a sheet under steady light give the same
  frames, and the texts judge what the screen shows.
- **Linking changes that overlap by more than half** finds an object that stays visible and one that
  vanishes, without estimating the motion. It adds no failure on Trace's 792 recorded verdicts, the 24
  harmless clips or the flashing footage. Moving objects under steady light, pans and areas lit in turn that
  pass today still pass.
- Following the motion finds, for ITU-R, only the object that stays visible. It bridges a vanished one only when
  it keeps going without a match, which breaks six of Trace's verdicts. It also often measures objects too
  large: 28% for one that covers 24.0% of the frame, 44% for one that covers 30% during a pan. Counting on
  regions fails areas lit in turn. Both together add up their errors.

[ADR 0462](../adr/0462-a-moving-flash-is-counted-by-linking-changes-that-overlap.md) proposed the linking.
seizurecheck now counts this way, in a form that goes further
([ADR 0465](../adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)). [What was
built](#what-was-built) has its results. The tables before that section are those of the measuring program.

## What the rule texts say

Read on 2026-12-23, and ISO on 2026-12-24, in the sources that [sources](sources.md) lists. The clauses are
restated here.

| Rule set | Concurrent area | A flash that moves | Motion compensation |
|---|---|---|---|
| ITU-R BT.1702-3 | Annex 1, Guideline 1 counts opposing changes of luminance and limits the combined area of flashes that occur at the same time to a quarter of the screen. It does not say that successive changes have to hit the same place | Silent | Annex 3, Figure 4 puts motion estimation and compensation before the flash measurement. Its stated purpose is to avoid spurious detections from panning and moving objects. It gives no method and calls the framework an example that needs further study |
| Ofcom Annex 1 | Paragraph 3 and 3.1.1 set the same limit in the same terms | Silent. Motion comes up only for patterns, in paragraph 5 | Silent |
| WCAG 2.2, 2.3.1 | The threshold is on the area that flashes at the same time inside any 10 degree field. The Understanding page speaks of a contiguous area | Silent | Silent |
| Trace 2024 proposal | A transition counts when the areas that change within 20 ms of each other add up to a quarter of a window. The sentence does not ask for the same place each time | Silent | Silent |
| NHK/JBA 2020 | Rule 1 (2) limits the area that flashes at the same time to a quarter | Silent | Silent |
| ISO 9241-391:2016 | 5.2.1 b) limits the area that flashes at the same time to a quarter of the screen. The example flow chart in Figure 2 asks first whether a pair of opposing changes covers more than a quarter, and last how many flashes fall in a second. Neither asks for the same place each time | Silent. Motion comes up only for patterns, in clause 4 and in 5.3 | Silent. Figure 1 goes from the pixels of the picture straight to the analysis of flashes and patterns |

Two consequences:

- Motion compensation in Annex 3 is there to remove false alarms. It is no authority for a count along the
  motion that adds failures.
- What makes a moving flash pass is the count per pixel. That count rests on Trace's lists and on the method that
  Harding FPA publishes ([ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md)), not
  on a rule text.

Harding FPA does not settle a moving flash. It counts the transitions of each pixel after it has
compensated for motion and noise ([flash measurement details](flash-measurement-details.md)). How it
finds the motion is not published. In 2004 its maker gave a limit of 1/8 of the screen per frame
([ninth attempt](motion-ninth-attempt.md)). So its count may follow an object that flashes, or may
drop it as motion.

## What Trace's lists settle

The interference lists hold two areas that change at different moments. Where the expected result is a
pass because no place flashes often enough, the two areas share at most 37% of the smaller one, and in
`f002c015_f001cs012` they share nothing. Two more expected passes share 40%, but the lists pass them on luminance,
so they are left out. The shares were counted in the area masks in
`crates/seizurecheck-testgen/vendor`.

Two successive changes of the patch in issue 300 share 70 to 90% of it. So the lists say that areas lit in
turn pass up to a share of 37%. They say nothing about areas that overlap more.

## The verdict for the frames of issue 300

The two histories were generated again and are equal byte for byte. Their SHA3-256 is
`fe058d3b58992d044b32cf507cd39147c0b467c9f2774c3ea6056546b42f2c86`, as the issue says. No count can tell
them apart, so the question is only what the frames get.

They should fail ITU-R, Ofcom, ISO and NHK/JBA. Each change covers 30% of the screen at once,
against a limit of 25%, and 11 changes follow in 0.77 s, where at most six may fall in a second. No text, list or published
method read for this page settles the case. Two short searches found no study of a flash that moves over the retina. So
the stricter reading applies ([ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md)). The scene is 4 pixels high, so it stays
under the window of WCAG and the Trace proposal. At 1920 by 1080 the same movement fails those too.

The price: a sheet with wide bands that slides past under steady light fails when it gives these frames.
The same already holds for bars that pass a pixel more than three times a second.

## What was measured

Each count is added to today's, so no failure of today can turn into a pass.

- **Follow.** Blocks of 48 pixels are matched from frame to frame, and transitions are counted along the
  path. Three forms: matching by absolute differences as JP2007193192A describes, matching by correlation,
  which also gives flat blocks the motion of the nearest edge, and the same form that keeps going where
  nothing matches. The last one is the way to bridge an object that has vanished. All search 144 pixels a
  frame each way.
- **Region.** Today's count on the mean of a box of about 96 to 384 pixels, one cell wider than its name.
- **Follow or region.** A failure of either.
- **Link.** Pixels that touch and change the same way at one frame by the critical difference form an area.
  The change may take up to 66 ms.
  An area under 0.05% of the frame is dropped.
  - It continues an area that changed the other way in the last second when more than a share of each lies in
    the other. Of several, the one with the most changes behind it counts, then the newest.
  - A change in the same direction within 70 ms that overlaps as much is the same change, still going on. It
    keeps the larger of the two areas.
  - A row with more changes in a second than the rule set allows is over the count. Its area is the smallest
    in the row. Rows over the count at the same time add up.
  - For the 10 degree field of WCAG and the window of the Trace proposal, the area is the part of the newest
    change that lies in the field. The Trace proposal also keeps its condition that a quarter of a window
    changes within 20 ms.

The program is in `docs/research/moving-flashes`: [run.sh](moving-flashes/run.sh) runs it and
[tally.py](moving-flashes/tally.py) prints the tables. It is a separate implementation, not a build of
seizurecheck. It uses the luminance and colour measurement of seizurecheck, on cells of 6 pixels at 1920 by
1080. Today's verdicts come from seizurecheck itself: run on the scenes, pinned for Trace and the footage.

## The scenes

126 scenes, most at 1920 by 1080 and 30 frames a second. An object crosses the picture once.

- **A, stays visible:** white, then grey, on black. Plain and textured, 0 to 200 pixels a frame, 120 pixels
  to half the frame wide, partly hidden behind bars, growing, red, and during a pan.
- **B, vanishes:** the same, with the dark state equal to what lies behind it.
- **C, steady light:** moving objects, and pans over blocks and bars.
- **D, lit in turn:** two to four areas that share 0 to 80%, two separate lights, and groups of small lights.
- **E, under a limit:** three flashes a second, 15 cd/m2, or 20% to 24.8% of the frame.

Failures added, out of the scenes that pass today, for ITU-R / WCAG / the Trace proposal:

| Count | A | B | C | D | E |
|---|---|---|---|---|---|
| Follow, as JP2007193192A | 1 / 5 / 6 | 0 / 2 / 1 | 0 / 1 / 3 | 1 / 0 / 2 | 1 / 1 / 1 |
| Follow, by correlation | 14 / 14 / 13 | 0 / 6 / 5 | 0 / 0 / 2 | 1 / 0 / 1 | 4 / 5 / 5 |
| Follow, and keep going | 16 / 14 / 13 | 10 / 13 / 10 | 0 / 0 / 1 | 1 / 0 / 1 | 5 / 7 / 7 |
| Region of 96 pixels | 3 / 0 / 1 | 1 / 1 / 0 | 0 / 0 / 1 | 2 / 2 / 3 | 0 / 0 / 0 |
| Region of 192 pixels | 4 / 2 / 3 | 3 / 6 / 4 | 0 / 0 / 1 | 3 / 4 / 4 | 0 / 1 / 1 |
| Region of 288 pixels | 5 / 5 / 5 | 9 / 8 / 7 | 0 / 0 / 1 | 6 / 4 / 5 | 0 / 3 / 2 |
| Region of 384 pixels | 8 / 6 / 6 | 11 / 10 / 8 | 0 / 0 / 1 | 7 / 4 / 4 | 3 / 5 / 5 |
| Follow by correlation, or region of 192 | 15 / 14 / 13 | 3 / 7 / 6 | 0 / 0 / 2 | 3 / 4 / 4 | 4 / 5 / 5 |
| Follow by correlation, or region of 384 | 15 / 14 / 13 | 11 / 11 / 9 | 0 / 0 / 2 | 7 / 4 / 4 | 5 / 7 / 7 |
| Link, over 40% | 13 / 11 / 12 | 17 / 15 / 14 | 0 / 1 / 0 | 1 / 0 / 0 | 1 / 7 / 7 |
| **Link, over 50%** | 12 / 9 / 10 | 16 / 14 / 13 | 0 / 0 / 0 | 0 / 0 / 0 | 1 / 7 / 7 |
| Link, over 60% | 8 / 5 / 6 | 11 / 9 / 8 | 0 / 0 / 0 | 0 / 0 / 0 | 1 / 4 / 4 |
| Scenes that pass today | 29 / 22 / 23 | 28 / 26 / 25 | 12 / 10 / 13 | 8 / 5 / 7 | 11 / 11 / 11 |

More is better in A and B, and zero is right in C and D. In E most failures of WCAG and the Trace proposal are
right: an object that covers 20 to 24.8% of the frame is under the limit of the frame and fills the 10 degree field
those two use.

What decides:

- **The area.** A visible object that covers 24.0% of the frame reads as 28% when it is followed and as 24% when
  it is linked. On a black background, an object that covers 24.8% passes and one that covers 26% fails with the link.
- **The patent's matching sits just under the limit.** The textured object that covers 30% of the frame and moves
  58 pixels a frame reads as 24.9% there, so it passes and the row shows 1 of 29. An earlier sketch of the same
  method read a similar scene as 41%, on a coarser image and with another texture
  ([issue 851](https://github.com/martinfrancois/seizurecheck/issues/851)). The cause of the gap was not traced.
  Plain objects are missed in both.
- **A background between the two states.** An object that covers 24.8% and turns from white to black on grey fails
  ITU-R with the link. The strip it uncovers changes from white to grey at the same time, so 27.8% of the frame
  changes at once. This is the one ITU-R failure in E. Following fails it too.
- **The share.** Over 40% a fast pan over blocks of 240 pixels fails WCAG, although it passes today. The same
  happens pixel by pixel. Over 60% misses objects that move 80 pixels a frame. The areas in turn that share
  40% fail at 40% only on the 6 pixel cells, which round their share up. Pixel by pixel they pass.
- **Not every scene in A and B should fail.** Some objects are under a quarter of the frame, or cross it in six
  changes or fewer.

What the link still misses:

- **A large jump.** An object that moves half its width or more from its last lit frame to its next one. With a
  patch 576 pixels wide, a gap of 49% fails and one of 52% passes. Asking for less overlap would find more of
  them, and would fail the pan above.
- **A partly hidden object under the limits of the whole frame.** Behind bars, each visible piece makes its own
  row, which is short where the object enters or leaves. An object 800 pixels wide reads as 9% and passes ITU-R.
  WCAG and the Trace proposal fail it today already. Following finds it when it is textured (31%).
- **Small fast objects under WCAG and the Trace proposal**, because of the jump. One of 240 by 160 pixels at 58
  pixels a frame passes. Following finds it when it stays visible, and only under WCAG when it is textured.
- **Dark texture.** Parts darker than the critical difference allows do not count, as today. A textured object
  that covers 30% of the frame reads as 24.7 to 27%, so one of the scenes passes ITU-R. Two more that stay visible
  are missed although they jump only 42% of their width.

Areas lit in turn that share more than half count as one moving flash. Where they come round again, they fail
today already, because the shared part flashes often enough. Where they pass over the picture once, they give
the same frames as a moving patch and would newly fail.

## Trace's 792 recorded verdicts

| Count | Failures added |
|---|---|
| Follow, as JP2007193192A, and by correlation | 0 |
| Follow, and keep going | 6: three videos, each under WCAG and the Trace proposal |
| Region, all sizes | 0 |
| Follow by correlation, or a region | 0 |
| Link, over 40%, 50% and 60% | 0, after one video was measured pixel by pixel |

- `f007c032`, `f008c035` and `f008c036` of `30fps_alternating_01` hold one area in several parts that stands
  still. It changes eight times in 1.1 s and passes on count, because no second holds more than six changes. The
  likely cause of the failure, which was not traced: with no match to correct it, the path keeps a wrong
  movement and drifts across the edges of the area, which adds changes.
- `wcagc_30fps_area02/a006f038` fails WCAG with the link on cells of 6 pixels. That is the grid: this program's
  own count per pixel does the same there. Pixel by pixel the area is 24.9% of the field, and it passes.

## Footage

No count adds a failure on the 24 harmless clips or on the flashing footage of
[the reference set](../reference-set/real-footage.md). So no verdict changes on footage.
Where ITU-R passes today, the largest linked area is 5.1% of the frame, in the film between 0:08 and 0:17. Where
the Trace proposal passes, it is 6.5% of the window, and where WCAG passes it is zero.

The footage does not show that the link finds real moving flashes: the set has no clip where that is the only
hazard. The whole files of the film, the thunderstorm and the weapons fire fail every rule set already, so they were
measured on their pinned ranges only.

## The options for an object that vanishes

| Option | Finds B, ITU-R | Extra false failures, ITU-R unless named |
|---|---|---|
| Leave it as not checked | 0 of 28 | none |
| Follow, and keep going | 10 | 6 Trace verdicts, objects that cover 24.8% of the frame, visible ones from 24.0%, areas in turn that share 40%, and 1 of 13 steady scenes under the Trace proposal |
| Region of 192 pixels | 3 | 3 of 8 scenes with lights in turn (4 of 5 under WCAG), and 1 of 13 steady scenes under the Trace proposal |
| Region of 384 pixels | 11 | 7 of 8 scenes with lights in turn, objects that cover 24.8% of the frame, and 1 of 13 steady scenes under the Trace proposal |
| Follow, or region of 384 pixels | 11 | the same 7, objects that cover 24.8% of the frame, visible ones from 24.0%, and 2 of 13 steady scenes under the Trace proposal |
| **Link, over 50%** | 16 | an object that covers 24.8% on a background between its two states |

This page recommends the last one. It also covers the object that stays visible, so A needs no solution of its own. For A
alone, following finds 14 of 29 scenes against 12, but it also fails objects that cover 24.0% of the frame, areas in
turn that share 40%, and two pans under the Trace proposal.

## What was built

seizurecheck adds up its own transitions in cells of 8 by 8 pixels and links them, as
[ADR 0465](../adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md) describes. Three things differ from the
program above. All changes of a frame in one direction also count together, so the pieces of an object behind bars add up.
A change is also compared with an earlier one where the object would be if it went on as it last moved. And the edge of
something that slides does not count.

`run.sh built <output directory>` writes the verdicts of seizurecheck itself. 78 scenes joined the 126: lights that step
across the picture, scrolling text, objects that move on while hidden, and a moving flash beside other lights, pans, noise
and moving discs.

Failures the count adds, out of the scenes that pass without it, for ITU-R / WCAG / the Trace proposal:

| Scenes | Added | Passed without it |
|---|---|---|
| A, stays visible | 10 / 12 / 10 | 29 / 22 / 23 |
| B, vanishes | 17 / 15 / 13 | 28 / 26 / 25 |
| C, steady light | 0 / 0 / 0 | 12 / 10 / 13 |
| D, lit in turn | 0 / 0 / 0 | 8 / 5 / 7 |
| E, under a limit | 1 / 7 / 7 | 11 / 11 / 11 |
| Moves on while hidden, behind bars, small, or dark on white | 5 / 11 / 11 | 19 / 17 / 16 |
| Lights that step, sharing 0 to 40% of their width | 0 / 0 / 0 | 24 / 24 / 24 |
| Lights that step, sharing 54% | 3 / 3 / 3 | 3 / 3 / 3 |
| Running lights, scrolling text, steady discs and a fence that passes | 0 / 0 / 0 | 3 / 2 / 5 |
| A moving flash with company | 6 / 2 / 2 | 6 / 2 / 2 |
| The same company without the flash | 0 / 0 / 0 | 5 / 3 / 4 |

- **Behind bars** an object that covers 30% of the frame reads as 30% and fails.
- **Texture** decides two scenes of A that the program failed: pixel by pixel, less than a quarter of the frame changes by the
  critical difference. They pass where they stand still too.
- **Trace's videos:** none of the results of the 346 videos changes.
- **A light that ramps over two frames** has to be dated at the first. Before that was so, 16 of Trace's videos failed by one
  frame.
- **Steady pictures that slide,** from `run.sh sweep`: 8,679 pans over bars of 40 to 475 columns of chance widths, at 6
  to 89 columns a frame of 480. In 6,193 of them each place flashes less than 2.9 times a second. 3 of those fail WCAG by
  the count alone, and none fails another rule set by it. If edges counted, 388 would fail WCAG and 344 the Trace proposal,
  measured by the same sweep with `is_an_edge` in `moving_count.rs` always false.
  Of 609 single lit objects that cross the picture at 8 to 120 columns a frame, the count fails none.
- **Flashes over a pan,** from the same sweep: 1,500 objects of 60 to 199 columns that flash 7.5 times a second. Over black 443 fail WCAG by
  the count alone, and 434 of those fail over a pan of grey bars too. For the Trace proposal it is 433 of 450, and for
  ITU-R, Ofcom and ISO all 36. Counting edges would find no more. Narrower objects can be lost: one of 48 by 160
  pixels passes over bars that slide 32 columns a frame, and would fail if edges counted. Under steady light, 1 of the 1,500 objects fails over
  the pan, under WCAG.
- **Footage:** no verdict changes on the 29 files of [the reference set](../reference-set/real-footage.md). The count adds
  one failure, under WCAG, to a film that fails anyway: it closes a gap of 0.1 seconds between two failures of the count
  per pixel at 8:10 in *Tears of Steel*.
- **Time:** on the benchmark film of `film_speed` with 4 threads, 2.4% more time for all six rule sets and 2.0%
  more for Ofcom alone. See [performance](../performance.md#flashes-that-move).

## What was not checked

- Verdicts of Harding FPA or another analyser on these scenes.
- PQ and HLG, interlaced fields, and the scenes at any rate other than 30 frames a second. The tests of seizurecheck
  hold the limit of one second at nine rates.
- Whether a moving flash is as hazardous as one that stands still. The two searches were short and do not show that
  no study exists. A search by keyword on 2026-12-24 through the studies and books at hand found tests of gratings that
  drift or swing ([Binnie et al. 1985](https://doi.org/10.1016/0013-4694(85)91065-x)), and none of a flash that moves.
