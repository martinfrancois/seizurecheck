# Motion, eighth attempt: three conditions on a whole failure

Measured on 2026-12-23 for [issue 397](https://github.com/martinfrancois/seizurecheck/issues/397) and
[issue 37](https://github.com/martinfrancois/seizurecheck/issues/37), on seizurecheck at `0af6333f`.
Harmless motion can fail a rule set. The aim was a method that stops this and still fails
everything that flashes.

**No method is adopted, and no verdict changes.** The last form tried, form C, lost no flash that it
was tested on, and cleared five of nine harmless cuts that were not used to build it. In the reference
set it clears none of the eight failing harmless clips that were run. The form before it, form B,
cleared the credits clip and also passed two flashing scenes. [ADR 0461](../adr/0461-a-review-of-whole-failures-by-three-conditions-is-not-adopted.md)
records the decision.

"Clears" on this page means that a failure of today is removed. It says nothing about a video beyond
that failure.

## What was known before

- The [fourth attempt](motion-fourth-attempt.md) measured light over a region. It passes lights of 4
  pixels that are lit in turn.
- The fifth to seventh attempts are in the comments of issue 37. The fifth used optical flow. The
  sixth matched blocks of the picture. It cleared the credits under every rule set and the street pan
  under all but WCAG, and left five other harmless clips failing. It lost the blurred laser grid of
  Tears of Steel at 210 s under ITU-R and Trace, because the beams look like lines of scrolling text.
  No form of the seventh kept the grid under both while the credits passed.
- A sketch of the motion compensation in patent
  [JP2007193192A](https://patents.google.com/patent/JP2007193192A/en) cleared the credits and the
  street pan. Used alone it passes lights lit in turn.

Two results of that sketch were run again. The hologram reads 32.4% of the frame without and 28.1%
with compensation, the rifle 69.5% and 42.1%, as reported. The laser grid reads 5.9% and 0.1%
(reported: 5.9% and 0.0%). Its street pan, car park and lights lit in turn were not run again.

## Three ideas, each ruled out

They ran outside seizurecheck, on a copy of the count in Python. The copy gives 40.4% for the laser
grid under ITU-R where seizurecheck gives 39.4%, at the same times, 210.46 to 211.25 s. Each prediction was
written before its run.

| Idea | Prediction | Result |
|---|---|---|
| Clear a failure when the picture averaged over a box is within the limits of the rule set that failed | At the box that clears the credits, the grid still fails ITU-R and Trace | Ruled out. At a box of 24 pixels of a 1,920-wide frame the credits fall to 1.0% under ITU-R, and the grid to 11.8% with no Trace area. |
| Clear a failure when a motion checked forward and backward explains almost all of it | Unexplained share: credits under 10%, grid over 40% | Ruled out. Credits 25%, grid 27%, a tracking shot 19%, moving panels 40%. The order is the same with tiles of 16 and 64 pixels and with twice the tolerance. |
| Call content repeating when the averaged picture correlates with itself along the motion | The grid repeats, the credits do not | Ruled out. After averaging, 88% of the credits repeat and 24% of the grid. |

One number of the first table pointed on. Averaged over that box, the grid still covers 55.4% of a
WCAG window. The credits cover 4.0%.

## The combined method

It reviews one failure as a whole: one unbroken span of one rule set. The count itself stays as it
is. A failure is kept with its area and times unless every condition holds on every frame, and then
the whole failure goes.

1. **Averaged picture.** The mean over a box of 24 pixels breaks no luminance flash limit of any rule
   set, not only of the one that failed.
2. **Motion.** In every frame at least 90% of the transitions at failing pixels lie in tiles of 48
   pixels that a motion explains. A motion explains a transition when the frame before, moved by it,
   is within 16 code values and the one before that within 32. It explains a tile when two thirds of
   the tile's transitions match, and then all of them count. The picture must not
   repeat along the motion within a third of a second, the period of three flashes a second, and must
   not have been in the same place within the last second. What is left must fit in a quarter of a
   WCAG field.
3. **Light along the motion.** The state of the count is carried along the motion of each tile and
   the picture is counted again. That count breaks no limit of any rule set either. This is the idea
   of the patent, used only as one more condition.

Sizes are pixels of a 1,920 by 1,080 frame. Only luminance flash failures of SDR content are
reviewed. Failures from red flashes and patterns are never touched.

What differs from earlier attempts: the region (attempt 4) and the motion (attempts 5 to 7) each miss
a different scene. The region misses small lights lit in turn, which the motion condition keeps. The
motion misses the laser grid, which the region condition keeps. Nothing is taken out of a pixel's
count, so a kept failure looks exactly as today.

### How the method changed while it was measured

The method was not fixed before the data was seen. A reader should weigh the results with that in
mind.

Before form B, the notes said that no further form would follow. Form C did, because it can only keep
more failures. A condition written down for it was that the credits clip still clears. It does not.

| Form | Change | Why | Result |
|---|---|---|---|
| A | Conditions 1 and 2. The rest is added up over the whole failure. | Found in the table of the first idea, so the film cuts can't confirm it. | Clears nothing in the reference set. The credits clip is kept: its rest reaches 32.1% of a field over 7 s. That run was stopped after three of its five failing rule sets. |
| B | The rest is added up over each second. | A pixel fails through the second before it, not through the whole failure. Made after seeing the 32.1%. | Clears the credits clip under all five rule sets it fails. **Passes two scenes that flash.** Ruled out. |
| C | Condition 3 is added. | Closes the hole of form B. It can only keep more. | Keeps all scenes. The credits clip is kept again. |

Before form A was fixed, judging every twelfth frame cleared two flashing scenes. All results here
judge every frame.

## Results

Forms A to C ran inside a prototype, kept under the tag
[`research/motion-eighth-attempt`](https://github.com/martinfrancois/seizurecheck/tree/research/motion-eighth-attempt)
with the scripts that made the scenes. The tag holds form C. Form B is the same without condition 3.
The prototype is off unless an environment variable turns it on, and it is not for merge.

Condition 3 is tested only once the other two hold, so a failure that B keeps, C keeps too. Rows that
name only form B follow for C in this direction alone. Whether C also clears what B clears in those
rows was not measured.

### What has to keep failing

| Input | Form | Result |
|---|---|---|
| The 12 scenes of `motion_acceptance.rs`, the pinned verdicts and digests of the Trace media (792 verdicts), and the rest of the `flash` tests | B and C | All 623 tests pass |
| 24 generated scenes at 960 by 1,080 with detail of 1 to 6 pixels: lights and rows lit in turn, noise, jumps, crawls with blinking, inverted or flashing parts, small patches of lights in a crawl | B | 21 flash or jump, and all keep every failure. 3 are plain crawls and pans, and pass. |
| 3 patches of lights in a crawl: just over a quarter of a field, hopping between two places, starting late | B | Every failure kept |
| 4 flashing files: two of lightning, a stroboscope installation, a film of the US Department of Defense | B | All 55 failures kept, with the same times and areas |
| Tears of Steel, 17,620 frames | B | 202 of 206 failures kept. The laser grid between 204 and 216 s keeps every failure under all six rule sets. |
| Fine dots that pan and flicker between code values 240 and 224, or between 255 and 213 in steps of 14 | B | **Both pass all six rule sets. Both fail them today.** |
| The same two, and four variants: half the dots steady, a slower pan, smaller steps, a third of the frame | C | Every failure kept |
| Two flashes in one WCAG field, each made to be seen by another condition, in a crawl | C | Kept in all five tries. Condition 1 kept the first. The other four were kept by 27 to 32% against a limit of 25%, so not by much. |

The four failures of Tears of Steel that form B clears are at 162.0 to 163.3 s (Trace) and at 450.7,
711.6 and 712.0 to 713.8 s (WCAG). Their frames show a moving camera over a scene with steady light,
and the mean light of each has no reversal the size of a flash.

The two scenes that form B passes matter more than the rest of the table. Every acceptance test, every
Trace verdict and every flash in the films kept its result, and the method still lost a hazard. Those tests are not
enough to accept a method that follows motion. The cause is the tolerance of 16 code values from frame
to frame. Near white it is 26 cd/m2, and small steps add up.

### Harmless clips of the reference set

Nine of the 24 clips fail at least one rule set today. No form makes another clip fail.

| Clip | Form B | Form C |
|---|---|---|
| Tears of Steel, credits crawl | Passes all rule sets | Kept by condition 3 |
| Tears of Steel, street pan | Kept by condition 1 | Kept |
| Tears of Steel, dark interior | Kept by 1 and 2 | Kept |
| Big Buck Bunny, fade to black | Kept by 1 and 2 | Kept |
| Big Buck Bunny, meadow | Kept by 2 | Kept |
| Car park | Kept by 1 and 2 | Kept |
| Dog cart, 1947 | Kept by 1 | Kept |
| Sea waves at a pier | Kept by 2 | Kept |
| Big Buck Bunny, forest, 2160p | Not run | Not run |

### Films not used to build the method

Cuts of 7 to 12 s, mostly of end credits. Fourteen were made and nine fail today. Credits of Sintel,
Elephants Dream and Big Buck Bunny had been read with form A before, but no value was set from them.

| Cut | Fails today | Form B and form C |
|---|---|---|
| Elephants Dream, credits from 610, 625 and 638 s | WCAG | All three pass |
| Big Buck Bunny, credits from 580 s | WCAG | Passes |
| Caminandes: Gran Dillama, pan from 137 s | All six | Passes all six |
| Caminandes: Gran Dillama, from 128 s | All six | Kept by condition 1 |
| Sintel, credits from 820, 850 and 862 s | ISO, ITU-R, Ofcom, NHK/JBA | Kept by condition 2: 74 to 89% explained in the worst frame, 90% needed |

### Cost

The review is a prototype and nothing in it was tuned for speed. On a shared machine, form B took the
credits clip from 1.7 s to 84 s and Tears of Steel from 140 s to 1,452 s. Form C took 203 s for the
credits clip, next to other work on the machine.

## What blocks a method

1. **Fine text shimmers.** The credits move 3.75 pixels a frame in a picture 1,280 pixels wide. Their
   thin strokes meet the pixel grid at another place each frame, so followed along the motion their
   light really changes. That covers up to 31.8% of a WCAG field and 15% of the frame. Condition 3
   can't tell it from fine detail that flickers. Without condition 3, detail that flickers passes.
2. **Fast pans flicker when averaged.** Averaged over 24 pixels, a tracking shot of Tears of Steel
   still reads 52.1% under ITU-R, more than the laser grid with 11.8%. No box size separates them, so
   condition 1 keeps most pans.
3. **No text decides the hard cases.** Lights lit in turn and a repeating picture that moves can give
   the same frames ([ADR 0178](../adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md)).

## Why form C is not adopted

Form C broke no condition on flashes, so on that ground alone it is a candidate. The notes say so too.
It is still not adopted here, for four reasons:

- It clears no failing harmless clip of the reference set that was run.
- The credits crawl, the clearest case of issue 37, had to clear and does not.
- The hole in form B passed every test of the repository. Form C met only the flicker scenes made for
  that hole and one more kind of attack, and kept that one by small margins.
- It did not run itself on the flashing files or on a whole film.

Whether to take it further is a choice for martinfrancois.

## What would settle it

- Measured verdicts of an established analyser, such as Harding FPA, on the credits clip, the street
  pan, the laser grid, the acceptance scenes and the flicker scenes of this page.
- A source that says whether fine text that scrolls is a hazard at the viewing distance of each rule
  set.
- For another try at form C: a way to read light between pixels that removes the shimmer of the
  credits and still counts the flicker scenes. It has to be fixed before it meets new films, because
  the films on this page have now been seen. The flicker scenes and the split flashes belong in its
  tests from the start.

## What was not measured

- The two 4K clips, of which one fails today. HDR content and content with a stated display gamma, which
  the prototype never clears.
- Form C on the four flashing files, on the whole of Tears of Steel, on the 27 scenes and on six of the
  harmless clips. What form B keeps there, C keeps. Whether C clears the four failures of Tears of
  Steel and the three plain crawls and pans that B clears is not known.
- Footage of real screens or signs whose moving text flickers. Only generated scenes hold that case.
- The Ofcom curve is worked out from the light of an equal grey, which is an approximation for
  coloured pixels.
- Whether any person reacts to these pictures. Nothing here is medical evidence.
