# Motion, ninth attempt: what the sources say, and a count without the shimmer

Measured on 2026-12-23 for [issue 397](https://github.com/martinfrancois/seizurecheck/issues/397)
and [issue 396](https://github.com/martinfrancois/seizurecheck/issues/396), on seizurecheck at
`3d9cd888`.

**No method is adopted, and no verdict changes.** What came out:

- The maker of the Harding FPA published a limit for motion compensation in 2004: a move of up to
  1/8 of the screen per frame. Earlier pages of this repository said that no such text exists. The
  definition is recorded here and **not adopted**. An implementation close to it passes five scenes
  that seizurecheck fails on purpose, among them lights lit in turn.
- No source found says that fine scrolling text is a flash hazard at any viewing distance. The
  sources disagree on whether text can be a pattern hazard.
- One new form was built, form D. It brings the credits crawl from 31.8% to 25.5% of a WCAG field,
  and the limit is 25%. It is ruled out.
- A share of motion can't mark a false alarm. Motion explains 90% of a laser grid and 88% of a
  harmless pan.

[ADR 0495](../adr/0495-fine-balanced-changes-stay-in-the-count-along-the-motion.md) and [ADR
0496](../adr/0496-no-note-gives-the-share-of-a-failure-that-looks-like-motion.md) record the
decisions.

## What the sources say

### The maker of the Harding FPA published a limit

Cambridge Research Systems, which made the Harding FPA, published explanatory notes to the British
guidance on flashing images. The
[file](https://web.archive.org/web/20050512043123/http://hardingfpa.co.uk:80/documents/explanatory_notes.pdf)
has 6 pages, is dated 2004-11-30 and was archived in May 2005. No earlier page of this repository
knew it. Its section 3.1.1 (ii) says, in our words:

- A change of luminance that comes from motion is generally exempt, because a viewer follows what
  moves.
- When something moves too fast to be followed, the viewer sees a flash. The notes put that point at
  a flicker of 3 Hz, and equate it with a move of 1/8 of the screen from one frame to the next.
- The analysis of flashes starts after motion up to that limit has been taken out. Of a faster
  motion, only the part up to the limit is taken out.

Section 3.1.1 (i) adds that flashing without spatial correlation, such as noise, is no flash
failure, and that a flashing region has to be connected and to cover at least one degree square,
1/75 of a 4:3 screen. Section 5 is about patterns only. It accepts text in a standard font at any
size and line spacing, elements on a square grid such as checkerboards, and patterns that flow
smoothly. A pattern that reverses or oscillates falls under the motion exemption where smooth motion
alone explains it, and is judged as flashing where it doesn't.

What this changes:

- [ADR 0178](../adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md) and the fifth
  attempt asked for a text that says which side lights lit in turn are on. These notes don't name
  such lights. They exempt every change that a motion of up to 1/8 of the screen explains. Lights in
  three or more groups that are lit in turn give the frames of such a motion, so by this definition
  they are motion. Two groups lit in turn move by half a period, which goes both ways. The notes
  don't say what then counts.
- By [ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md) a tool maker's published
  reading fills a gap where the texts are silent (step 1c). These notes are the only source found
  that gives a limit for motion.

Why the definition is not adopted all the same:

- **The rules are not silent on what counts.** No rule text exempts a change of luminance because
  motion made it. ITU-R BT.1702-3 Annex 3 names a motion step, but as an example framework, without
  a method or a limit and in order to avoid spurious detections. It doesn't say that a flash which a
  motion could also explain is no flash.
- **It would pass flashing.** The [fifth
  attempt](https://github.com/martinfrancois/seizurecheck/issues/37#issuecomment-7482114777)
  compensated motion with optical flow, without the limit of 1/8. It lost 10 of 37 generated
  flashing scenes and five of the 12 acceptance tests: lights in three groups lit in turn, lights in
  two groups that drift, a texture that jumps to the side and back, lights between the rows of a
  moving texture, and lights beside a pan. A limit of 1/8 of the screen brings none of them back,
  because their shifts are far smaller.
- They describe the analyser of 2004. The maker's FAQ still names compensation for motion, and the
  manual, in version 3.6.0, counts transitions after allowing for motion. The manual also says that
  version 3 is more lenient to complex, rapid motion than the version before. No current document
  found repeats the limit.
- The reason they give is that a viewer follows what moves. Nobody can follow two things at once, or
  lights that jump from place to place. That objection is ours, not a source's.
- They support the exemption for noise and for text with a verbal communication by one researcher
  each. The one for motion has no source. For patterns that flow smoothly they give the same reason,
  that the viewer follows them, and cite Wilkins, Binnie and Darby 1980.
- They don't say how coarse noise may be. So the acceptance test of [ADR
  0140](../adr/0140-motion-stays-in-the-flash-count.md) with new noise in blocks of 4 and 8 pixels
  stays. Only a published source that exempts noise that coarse would lift it.
- Read by its letter, their rule on regions passes fine lights that go on and off together, because
  no single light covers a degree square. Used alone it is no option.
- The [Trace paper](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/) of 2024 doesn't know them.
  It says that no usable guidance on a threshold for motion compensation exists.

### Clinical work on moving patterns and text

| Source | Finding |
|---|---|
| Binnie, Findlay and Wilkins 1985 ([doi](https://doi.org/10.1016/0013-4694(85)91065-x)) | Gratings that oscillate or reverse provoked the most. Gratings that drift one way, at 0.89 to 14.3 degrees a second, provoked almost nothing |
| Wilkins 1995, *Visual Stress*, p. 31 | A pattern that drifts in one direction is very unlikely to provoke at any speed |
| Harding and Harding 2010 ([doi](https://doi.org/10.1016/j.apergo.2008.08.005)) | A grating that drifts in one direction does not provoke |
| Harding and Jeavons 1994, case 5.15, p. 120 | **A child of 10 had seizures while data scrolled on a computer screen**, and also while watching television. The patient did not react to flicker, but to gratings of 2 to 6 cycles per degree |
| ISO 9241-391:2016, clause 5.3, note 2 | Text can provoke highly photosensitive people where its spacing makes stripes that meet the pattern criteria |
| Binnie et al. 2002 ([doi](https://doi.org/10.5594/J15330)), p. 326 and 327 | Running feet, passing trains and fast pans are false alarms of the authors' broadcast survey |

The drift studies used gratings that moved smoothly while the patient looked at a fixed point. None
tested video in which a pattern steps by a large part of its period. The case of the child is one
patient, who reacted to stripes and not to flicker. So the trigger may have been the stripes of the
lines instead of the scrolling.

So no source found says that fine scrolling text is a flash hazard, at any rule set's viewing
distance. As a pattern the sources disagree: the maker's notes accept text at any size and spacing
on one researcher's verbal communication, and ISO says that some spacings can provoke. The clinical
sources agree that motion in one direction provokes far less than reversal. That supports a method
that tells the two apart. It does not give one.

## Form D: the shimmer left out

Form C of the [eighth attempt](motion-eighth-attempt.md) lost no flash it was tested on, and kept
the credits crawl because thin strokes shimmer on the pixel grid while they move. Form D changes its
third condition only. The count that follows the light along the motion leaves out a change that is
both:

- **fine**: no block of 0.1 degree, 4 pixels of a 1,920-wide frame, around the pixel changes in one
  direction, and
- **balanced**: in the box of 0.2 degree around the pixel, the changes of the code values along the
  motion add up to less than a quarter of their absolute sum.

A stroke that lands between two pixels moves its light by less than a pixel, so its changes should
balance. Light that flickers comes and goes, so its changes should not. The two sizes are those of
WCAG's exemption for fine balanced patterns ([ADR
0055](../adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md)), and a quarter is the
balance limit of [ADR 0140](../adr/0140-motion-stays-in-the-flash-count.md). ITU-R BT.1702-3 Annex 3
has a filter against fine patterns for the same purpose.

The form, five predictions and what would rule it out were written down before the first run. It was
ruled out if the credits crawl did not clear, or if a scene that flashes did.

### Result: ruled out

| Input | Largest area along the motion, of a WCAG field (limit 25%) | Of the frame | Result |
|---|---|---|---|
| Credits crawl, form C | 31.8% | 15% | Kept |
| **Credits crawl, form D** | **25.5%** | 10.8% | **Kept**, by 4 of its 193 frames |
| Dots that pan while each brightens as its neighbour darkens, 2 px, between code values 240 and 224 | 30.4% | 11.7% | Kept |
| The same in steps of 14 from 255 to 213 | 30.9% | 12.1% | Kept |
| The same with dots of 3 px | 34.8% | 17.2% | Kept |
| Dots that brighten or darken by chance, 2, 4 and 8 px, five scenes | 43.2 to 64.5% | 32.6 to 53.6% | Kept |
| The eighth attempt's dots that flicker during a pan, scenes A, B, C, E and F | 37.9 to 58.4% | 19.7 to 51.8% | Kept |

The three scenes with dots that swap brightness with their neighbour were added after the first
scene had run, because dots that change by chance rarely balance in so small a box. Their
predictions were written before their own runs.

Four more scenes never reach the count along the motion. The dots of scene D, which pan by 1.5
pixels, scene A standing still, and dots that change by chance standing still are kept by the motion
condition. Scene B standing still is kept by the averaged picture. The split flash G3 is kept
because the rest that no motion explains covers 29.0% of a field. No scene cleared. The predictions
that dots of 2 and 3 pixels would pass wrongly were wrong too.

The form takes the credits from 31.8% to 25.5% and not below the limit. The half point matters less
than the next row. The harmless crawl reads 25.5% and a flicker made against the form reads 30.4%. A
limit between them would be a value fitted to one clip and one scene. So no value was changed and no
second form was tried.

## Can a note say that a failure looks like motion?

[Issue 396](https://github.com/martinfrancois/seizurecheck/issues/396) asks for a note under a
failure that leaves the verdict alone. It should appear on the harmless clips that fail through
motion and on no flash of the reference set, or say that it can't tell. The parts of the eighth
attempt were measured as such a signal:

- **Steady**: the share of all frames of the failure whose picture, averaged over 24 pixels, is
  within every luminance flash limit.
- **Moved**: the share of the transitions that a motion explains and that neither repeats nor
  returns, over up to 16 frames spread over the failure and the second before it.
- **Worst**: the same share in the worst of those frames.

ITU-R failures, or WCAG where the clip passes ITU-R:

| Clip | Steady | Moved | Worst |
|---|---|---|---|
| *Harmless* | | | |
| Tears of Steel, credits crawl | 100% | 100% | 99% |
| Tears of Steel, street pan | 0% | 88% | 76% |
| Tears of Steel, dark interior, two failures | 22%, 100% | 81%, 84% | 59%, 27% |
| Car park | 84% | 45% | 14% |
| Dog cart, 1947 | 32% | 25% | 11% |
| Sea waves at a pier, two failures | 100%, 100% | 89%, 97% | 79%, 91% |
| Big Buck Bunny, meadow, first 4 s | 100% | 82% | 31% |
| Big Buck Bunny, fade to black, two failures | 0%, 43% | 55%, 24% | 20%, 0% |
| *Flashing* | | | |
| Tears of Steel, laser grid | 10% | **90%** | 67% |
| The same grid, two short failures under WCAG | 100%, 100% | 74%, 83% | 52%, 3% |
| Tears of Steel, hologram | 0% | 50% | 5% |
| Tears of Steel, rifle fire, three failures | 0% | 38 to 55% | 1 to 33% |
| Stroboscope installation, first 8 s | 0% | 6% | 0% |
| The same, an earlier failure under WCAG | 86% | 78% | 52% |
| Lightning, two films, three failures | 0% | 2 to 14% | 0% |
| US Department of Defense film, three failures | 0% | 13 to 29% | 0% |
| *Generated* | | | |
| Text and dots that move steadily | 100% | 100% | 100% |
| Dots that flicker during a pan, scenes A and B | 100% | **100%** | 100% |
| Lights of 4 px lit in turn, 2 and 3 groups | 100% | 0% | 0% |
| New noise in each frame | 76% | 0% | 0% |

What this shows:

- **The laser grid looks more like motion than the street pan does**, 90% against 88%. A note on the
  pan is also on the grid, at any limit.
- Among the harmless clips, the car park, the dog cart and the fade read 24 to 55%, no more than the
  rifle fire and the hologram.
- Lightning, the stroboscope's main failure and the Department of Defense film read 29% or less. So
  a high share does say something. It doesn't say enough to rule out the grid.
- Asking for a steady averaged picture as well takes the note off the grid's ITU-R failure, and off
  the street pan too.
- Together, "steady in every frame, and at least 90% moved in every frame that was sampled" is true
  for the credits crawl and one of the two failures of the sea waves, and for no flash of the
  reference set above. It is also true for fine dots that flicker while they pan. The eighth attempt
  judged every frame and kept the sea waves by its motion condition, so with every frame read, the
  credits may be the only ones left.
- Repeating motion is recognised: lights lit in turn read 0%.

The measured shares of [pull request 707](https://github.com/martinfrancois/seizurecheck/pull/707),
18.6 to 21.6% for the credits, 0.5 to 6.2% for the street pan and up to 51.4% for waves, are far
lower. It shifts by whole pixels while the credits move by 3.75, which is the likely cause. Better
matching raises the harmless shares, and the laser grid reads high with it too.

So the condition of issue 396 can't be met by a share, whichever way it is counted. What can be
built is narrower: a note for fine detail in steady motion. It would be on two of the nine harmless
clips that fail, one of them for half its failures, and on the five cuts of other films that form B
of the eighth attempt cleared, since it asks for the same two things. And it would have to say that
fine detail that flickers while it moves looks the same.

The cost is high for that. With 3 threads for the analysis and up to 5 for the measurement, on a
shared machine, the credits clip took 229 s with the measurement and 33 s without. The prototype is
not tuned, and those times were taken while other programs ran.

## What would settle it

[Issue 397](https://github.com/martinfrancois/seizurecheck/issues/397) stays open as research until
this exists:

- **Measured verdicts of the current Harding FPA** on the credits crawl, the street pan, the laser
  grid, lights in three groups and the flicker scenes. They would show whether the definition of
  2004 still holds, and what the analyser that broadcasters accept does with the scenes that flash.

If those verdicts pass the harmless clips and fail the flashing scenes, the fifth attempt is the
nearest start. It passed every motion false alarm in the footage it was run on under ITU-R, though
not a generated pan of stripes. With a tolerance of 4 code values it also kept the Trace test that
it lost at 8. It has to win back the scenes it lost. Its results on the laser grid, on the flicker
scenes and under the other rule sets are not known.

## What was not measured

- Form D on the `flash` tests, the four flashing files, the laser grid and the other harmless clips.
  The credits had already ruled it out.
- For the note: the clip of Big Buck Bunny in 2160p, which fails today, the last 4 s of the meadow,
  one failure of the Department of Defense film at 251 s, whose cut did not open, and the lightning
  outside the cuts. The shares come from up to 16 frames of each failure.
- The code of pull request 707. Its shares are those of the review of 2026-12-18 on that pull
  request. For this page its diff was read and not run.
- Whether any person reacts to these pictures. Nothing here is medical evidence.

The prototype is under the tag
[`research/motion-ninth-attempt`](https://github.com/martinfrancois/seizurecheck/tree/research/motion-ninth-attempt)
with the scenes, the predictions and the scripts. It is off unless an environment variable turns it
on, and it is not for merge.
