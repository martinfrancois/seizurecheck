# Motion prototype

Measured on 2026-11-14 for [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37):
ordinary footage with motion in it failed as if it flashed. This page holds what was tried, what
each candidate measured, and which values lost. No candidate was adopted:
[ADR 0140](../adr/0140-motion-stays-in-the-flash-count.md) keeps motion in the count, because
the candidate that went furthest passes two kinds of generated content that flash. "Today" and
"before" on this page are seizurecheck as it is, and "candidate" is that reading with the values it
ended on.

How it was run. Two tools did the measuring, and neither is on `main`.

- A Python prototype (Python 3.13.16, NumPy 2.5.4) that extends the earlier prototype of the
  analysis model. It decodes with FFmpeg, applies the photometric models of the analysis model,
  detects transitions, applies a candidate, and counts per pixel as
  [ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md) says. It ran
  the first round of candidates on the clips below 1080p, on excerpts of the longer files, on
  generated scenes of 960 by 540 pixels, and on Trace's test media.
- A build of `seizurecheck` on top of `56331e0` (branch `scratch/motion-proto`, commit `9c18ec9`,
  not merged) with the motion test and the join added behind environment
  variables, used for every number that decides a value. Its results are what the engine gives.
  Where the two tools ran the same whole clip with the same candidate they agree to the pixel.

Neither tool is on `main`, so no figure on this page can be measured again from it. The Python
prototype was never committed. The build is commit `9c18ec9` on the branch `scratch/motion-proto`,
and the candidate as `seizurecheck-core` code is commit `39f8152` on the branch `feat/motion`; neither
branch is merged, and once one is deleted its figures can't be measured again. The two acceptance
cases of ADR 0140 are tests in `crates/seizurecheck-core/tests/flash/motion_acceptance.rs`, which hold
that they fail today. The verdicts seizurecheck gives the same footage today are pinned in
[real-footage-results.toml](../reference-set/real-footage-results.toml), and
`cargo xtask real-footage` checks them.

Candidates were compared on excerpts of the long files, cut with a lead-in of several seconds,
and on the small clips whole. The values the candidate ended on then ran once over every whole file. An
excerpt differs from the whole file by up to 2.3 points of area (the hologram under ITU-R has
53.5% on its excerpt and 51.2% in the whole film), because a pixel's last transition before the
excerpt starts decides whether its next one is an opposing change. A star marks a
number from an excerpt.

The footage is the 24 harmless clips and the five flashing files of
[the real-footage page](../reference-set/real-footage.md). Areas are the largest flash area of
luminance flashes, as a share of the frame for ITU-R, Ofcom and ISO (provisional), and of the
densest window for WCAG. Under the Trace proposal any admitted area fails. Bold marks a
failure.

Flashing footage is a hazard to view. Every judgement "from the frames" on this page was made on
still frames and contact sheets, never on playback.

## Results in short

The candidate that went furthest has two steps, both on the transitions of one frame and both
without anything kept between frames. The motion test drops the transitions of a box of 128
pixels in which rising and falling transitions balance, unless three quarters of the box
changed. The join then gives a flashing patch the pixels that moved with it without reaching
the critical difference.

| | Today | Candidate |
| --- | --- | --- |
| Harmless clips that fail ITU-R, Ofcom, ISO (of 23 with a verdict) | 2 | 0 |
| Harmless clips that fail NHK/JBA (of 23) | 2 | 0 |
| Harmless clips that fail WCAG | 7 | 4 |
| Harmless clips that fail the Trace proposal | 4 | 4 |
| Largest area of a harmless clip under Ofcom | 37.8% | 11.9% |
| Flashing files that fail each rule set | as below | the same |
| Hologram at 308 s of the film, ITU-R | 32.7% | 51.2% |
| LED flash at 0.9 s of the stroboscope file, WCAG | 31.2% | 48.2% |
| Tracking shot at 274 s of the film, ITU-R / Ofcom | 60.3% / 63.1% | 37.3% / 39.3% |
| Trace's sets: broadcast, WCAG, Trace proposal | 137 of 138, 48 of 52, 172 of 176 | the same |

Why it was not adopted:

- Lights that are lit in turn pass. Squares on a dark ground in two groups, half of them
  lit at a time, 7.5 flashes a second over 50% of the frame, fail the five rule sets of the
  command today with 50%. The candidate passes them under all five with 0% while the squares
  are up to half as wide as the box. [Why the candidate was not adopted](#why-the-candidate-was-not-adopted)
  has the table.
- Coarse noise passes. New noise in blocks up to a sixteenth of the box (8 pixels at 1920 x
  1080) passes the five rule sets. The texts cover fine noise only.

What else the numbers do not show:

- A false alarm stays. The tracking shot of the film still fails ITU-R, Ofcom and ISO.
  Two settings pass it and keep every flash that was measured, with margins of 0.2 to 2.8
  points. Margins that small are inside or near the 2.3 points by which an excerpt differs
  from its whole file, so the candidate keeps the false alarm and wide margins instead. The section on the
  tracking shot has the numbers.
- Thin margins. Two spans of the film pass ITU-R with 24.6% and 24.9% and fail Ofcom and
  ISO with 30.2% and 29.0%. One is a mix of beams and motion, the other is motion. The meadow
  clip fails WCAG with 25.6% of the window. One stretch of the stroboscope file fails Ofcom
  with 25.7% and passes ITU-R with 24.1%. None of these was tuned.
- Soft flashes grow. The join raises the area of a flash whose edge is soft. Muzzle flashes
  in night vision go from 8.8% to 19.4% under Ofcom and still pass.
- One new false alarm under WCAG. A whip of the camera at 572.8 s of the film fails WCAG
  where it passed. 19 other spans of the film that were motion stop failing.
- One test that seizurecheck already had would change its verdict, the one with new noise in every
  frame.

Under the Trace proposal the same four harmless clips fail as today, with smaller areas. The
proposal fails on any admitted area, so a smaller area changes no verdict.

## What the texts, the test media, the tools and the science say

This is step 1 of the
[four-step procedure](../adr/0015-four-step-procedure-for-interpretations.md).
[Flash measurement details, section 4](flash-measurement-details.md#4-motion-noise-and-grain)
holds the quotes with their sources.

### The texts (1a)

No text defines motion handling, and none says a moving edge is a flash.

- ITU-R BT.1702-3 Annex 3 lists the steps of a measurement. Three of them exist to keep
  things that are not flashes out of the count: a "Spatial filter: Reduce spurious detection due
  to noise and fine patterns", then "Motion estimation" and "Motion compensation: Reduce spurious
  detection due to panning and object motion". The annex gives no method and no number. It does
  say what the result must be: a pan and a moving object must not count.
- ITU-R and Ofcom forbid a sequence of flashes when "the combined area of flashes occurring
  concurrently" is over a quarter of the screen, and ISO limits the same area. ITU-R and Ofcom
  call a flash "a pair of opposing changes in luminance". The words describe an area that gets
  brighter and darker again. They do not describe an edge that crosses a pixel.
- WCAG's Understanding document says the combined area "means the total area that is actually
  flashing at the same time". WCAG also has the one exception in any text for changes that
  cancel out: a flash does not count when it is "a fine, balanced, pattern such as white noise
  or an alternating checkerboard pattern with 'squares' smaller than 0.1 degree". The reason
  given for the exception is the one that matters here: rises and falls that balance inside a
  small area do not change that area's luminance.
- The pattern rules of Ofcom (paragraph 5) and ITU-R (Attachment 1 to Annex 1) exempt patterns
  that "obviously flow smoothly across, into, or out of the screen in one direction", and ISO
  (note 1) has the same exemption. The texts treat smooth flow as less harmful than reversal.

### Trace's test media and the synchrony gate (1b)

None of Trace's sets has moving content
([Trace test media](trace-test-media.md)), so they cannot say what motion should give. They do
limit the answer from the other side: every candidate has to leave the 137 of 138, 48 of 52 and
172 of 176 agreements untouched.

The Trace 2024 proposal has its own gate
([ADR 0046](../adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md)): a
transition counts only when enough of a window makes it together. It still fails the street
pan, and the prototype shows why. In the pan about 12% of the frame rises and 12% falls in every
frame interval. In the densest window of the proposal 25% to 28% of the pixels rise and about
25% fall. The gate looks at each direction on its own and finds a quarter of the window going
the same way, so it admits both. It never subtracts one from the other. The net change in that
window is 5% to 9% of its pixels, 13.4% at the most. A gate that asks for agreement in one
direction does not notice that the other direction agrees just as much.

### What the tools publish (1c)

- Harding FPA says it "identifies a transition of at least 20cd/m2 at pixel level after
  compensation for motion and noise" and calls its algorithm "robust to motion, image noise and
  other non-flash activity". It publishes no method. Its manual also says a "camera pan or zoom
  etc can steadily increase the number of transitions", and that version 3 is "more lenient to
  complex, rapid motion". So the accepted tool removes some motion, and fast motion can still
  raise its count.
- IRIS and the Vidcheck patent do nothing about motion. FFmpeg's `photosensitivity` filter
  averages over a coarse grid, which blurs motion and flashes alike.
- PEAT publishes no method.

### The science (1d)

Fisher and others (2022, [DOI](https://doi.org/10.1111/epi.17175)) write that "A large neural
response and synchronization of neural activity are both necessary" for the response that
precedes a seizure, and give the case that matters here: "Drifting gratings ... do not provoke
seizures, presumably because they fail to synchronize the activity they evoke". Their source is
Binnie, Findlay and Wilkins (1985, [PubMed 2408857](https://pubmed.ncbi.nlm.nih.gov/2408857)),
who found that "The oscillating gratings were most, and the drifting least, epileptogenic". So
the same stripes are a hazard when they reverse in place and much less of one when they move.
What differs is whether a patch of the picture changes together. A moving edge makes one part of
the picture brighter while the part next to it gets darker. Averaged over a patch of the
picture a few degrees wide, the luminance stays the same. Under a flash the whole patch changes
the same way. That difference is what a reading can measure: do the rises and falls inside a
patch balance, or does one direction win?

What step 1 gives: motion must not count (1a), no published method exists (1a, 1c), fast motion
may still count in the accepted tool (1c), and the property that separates motion from a flash
is balance inside a patch (1a for WCAG's own exception, 1d). The size of the patch and the
limits are open. Step 2 measures them.

## The candidates and what each measured

This is step 2. Numbers are the largest luminance flash area in percent, under ITU-R and Ofcom
as "ITU-R / Ofcom" where both are given. ISO gave the same area as Ofcom on every file. Three
stretches of the film Tears of Steel decide most of the choices, so the tables show them:

- the **hologram** at 308 s, a projected picture that flashes every two frames while the camera
  and the actors move. The frames show a flash. It has to fail.
- the **tracking shot** at 271 s to 282 s, a fast camera move past railings, doors and windows.
  The frames show no flash.
- the **panel move** at 48 s, a camera move past steady glowing panels. No flash.

Two spans of the stroboscope file decide the rest. Its first seconds show a circuit board whose
LEDs flash, filmed by hand: the **LED flash at 0.9 s** and the **LED flash at 2.3 s to 3.0 s**.
The frames show a flash in both, and both fail WCAG today.

### Admit a transition only when enough of the frame or of a window makes it too

A transition counts when at least a quarter of the frame, or of a box around the pixel, changes
in the same direction in the same frame interval. This reads "concurrently" as "together".

| Form | Tracking shot* | Hologram* | Street pan clip | Trace agreement (broadcast, WCAG, Trace) |
| --- | --- | --- | --- | --- |
| A quarter of the frame, each direction on its own | not run | not run | not run | 137 of 138, 34 of 52, 122 of 176 |
| Net share (rising minus falling) of a quarter of a 64 pixel box | **28.9** | 25.0 | 5.0 | unchanged |
| Net share of a quarter of a 128 pixel box | not run | not run | not run | 127 of 138, 47 of 52, 167 of 176 |
| Net share of a quarter of a 256 pixel box | not run | not run | not run | 137 of 138, 44 of 52, 157 of 176 |

It loses. Each direction on its own lets a pan through, as the synchrony gate does. The net form
needs a share of the box, and a flashing area smaller than that share of a box never reaches it,
which is what Trace's sets with small areas test.

### Count the area per frame interval instead of per pixel

A frame interval is a flash transition when the area that changes in it is over the limit. The
street pan clip drops to 0%. The muzzle flashes pass with 71% where they failed, the dark
interior rises to 14%, and
[ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md) already measured
133 of 138 on Trace's interference sets. It loses.

### Blur the luminance before detection

A box mean of 4 to 32 pixels (at 1920 x 1080) before the detector, the place the analysis model
kept for a spatial pre-filter.

| Box | Credits crawl | Street pan clip | Hologram* | Panel move* |
| --- | --- | --- | --- | --- |
| none | **37.8** | **31.9** | **36.9** | **30.1** |
| 4 | **48.4** | **30.9** | **36.5** | not run |
| 8 | **56.1** | **25.8** | **34.2** | not run |
| 16 | 22.5 | 19.0 | **33.8** | 23.3 |
| 32 | 0.1 | 7.5 | **35.7** | 13.6 |

A narrow box makes the crawl worse, because lines of text turn into bands that brighten and
darken as they pass. At 32 pixels it separates the footage well: the hologram keeps its area and
the motion goes. It still loses, for two reasons that have nothing to do with motion. It moves
the edge of every flashing area: a black and white rectangle of 24.81% of the frame, which is
Trace's test just under the limit, grows by about 13 pixels on each side to about 26.7%. And a
checkerboard with squares of 2 or 8 pixels that reverses in place has a constant box mean, so it
passes ITU-R, Ofcom and ISO, which have no exemption for it. What the blur shows is that the
mean of a patch tells a flash from motion. The join below uses that without moving any edge.

### Compensate for motion by block matching

Each block of 16 pixels is compared with its best match within 16 pixels in the frame before,
the method ITU-R Annex 3 names. The street pan clip drops to 0.2%. The hologram drops from 37% to
7.3% and passes, and the lightning storm drops from 79% to 58%: the best match of a block that
just got brighter is any brighter block nearby. It also costs the most by far. It loses.

### Drop a transition when the box centred on it is balanced

The form of
[ADR 0055](../adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md) with a larger
box. With a box of 64 pixels and a balance limit of 1/4 the street pan clip drops to 1.5% and the
hologram to 26.4%. At 128 pixels the hologram passes with 24.5%. A pixel at the edge of a
flashing area has a centred box that lies half outside the flash, so the flash loses its rim.
It loses.

### Drop a transition when every box that holds it is balanced

A transition at the edge of a flash is held by a box that lies inside the flash, so the rim
stays. The rows marked "none" in the table of the next section are this form. It removes motion
best, and it loses on generated scenes: checkerboards with squares of 2, 8 and 32 pixels that
reverse in place, and stripes that reverse in place, all pass at 960 x 540. Every box larger
than the squares is balanced. ITU-R, Ofcom and ISO have no exemption for such patterns, and the
pattern check does not count checkerboards
([ADR 0097](../adr/0097-checkerboards-are-not-counted.md)).

### Drop a transition when every box that holds it is balanced and sparse

A pattern that reverses in place changes every pixel. A pan across the same pattern changes
half of them or fewer. So a box in which at least a share of the pixels has a transition keeps
both directions. This is the motion test of the candidate. Its three numbers are the box
side at 1920 x 1080, the balance limit and the dense share. The table has the motion test alone,
on whole files for the 21 small harmless clips that give a verdict, and on excerpts for the
film.

| Box, balance limit, dense share | Harmless clips failing ITU-R, Ofcom or ISO (largest area) | failing WCAG (largest) | failing Trace | Hologram* | Tracking shot* | Panel move* | Rifle fire at 491 s* |
| --- | --- | --- | --- | --- | --- | --- | --- |
| none (today) | 2 (37.8) | 7 (81.0) | 3 | **34.3** / **36.9** | **60.3** / **63.1** | **26.6** / **30.1** | **72.3** / **76.6** |
| 32, 1/2, 3/4 | 1 (28.6) | 5 (80.5) | 3 | **30.5** / **33.1** | **57.8** / **60.5** | **25.8** / **29.3** | **71.3** / **75.6** |
| 64, 1/4, 3/4 | 0 (24.9) | 5 (74.3) | 3 | **31.2** / **33.6** | **54.9** / **57.7** | 24.8 / **28.1** | **70.3** / **74.6** |
| 64, 1/2, 3/4 | 0 (19.0) | 4 (67.9) | 3 | **27.6** / **29.9** | **49.0** / **51.6** | 22.3 / **25.3** | **68.8** / **73.0** |
| 96, 1/2, 3/4 | 0 (8.2) | 3 (52.4) | 2 | **25.4** / **27.4** | **29.6** / **32.8** | 16.7 / 18.9 | **65.5** / **70.2** |
| 128, 1/8, 3/4 | 0 (24.6) | 5 (78.5) | 3 | **31.5** / **34.0** | **50.4** / **53.5** | 23.6 / **26.7** | **69.0** / **73.5** |
| 128, 1/4, 3/4 | 0 (11.9) | 4 (57.8) | 3 | **28.8** / **31.1** | **37.4** / **39.4** | 18.9 / 21.9 | **66.9** / **71.6** |
| 128, 3/8, 3/4 | 0 (5.9) | 3 (41.1) | 2 | **26.0** / **28.1** | 23.6 / 24.8 | 14.7 / 16.7 | **64.8** / **69.5** |
| 128, 1/2, 3/4 | 0 (2.5) | 2 (26.4) | 2 | 23.8 / **25.6** | 15.4 / 15.4 | 11.5 / 13.2 | **61.9** / **67.0** |
| 128, 3/4, 3/4 | 0 (1.5) | 0 (20.0) | 2 | 21.1 / 22.7 | 7.9 / 9.0 | 7.4 / 8.9 | **52.6** / **59.9** |
| 256, 1/4, 3/4 | 0 (2.5) | 0 (23.3) | 2 | 24.2 / **26.0** | 8.2 / 8.7 | 8.7 / 9.5 | **54.0** / **63.3** |
| 256, 1/2, 3/4 | 0 (1.4) | 0 (16.4) | 0 | 20.6 / 22.2 | 0.0 / 0.0 | 1.3 / 1.6 | **44.1** / **53.1** |
| 128, 1/4, 1/2 | 0 (20.1) | 5 (80.7) | 3 | **29.1** / **31.4** | **56.3** / **59.2** | 25.0 / **28.1** | **71.4** / **75.7** |
| 128, 1/2, 1/2 | 0 (13.0) | 5 (75.7) | 3 | 24.2 / **26.0** | **52.1** / **55.4** | 23.8 / **26.3** | **70.6** / **74.9** |
| 128, 1/4, none | 0 (9.4) | 4 (41.1) | 3 | **28.3** / **30.6** | **29.4** / **29.3** | 12.6 / 14.0 | **55.8** / **61.6** |
| 128, 1/2, none | 0 (2.5) | 0 (24.4) | 1 | 23.6 / **25.3** | 2.2 / 1.9 | 5.4 / 5.7 | **43.9** / **51.0** |

What the table says about each number:

- Box side. At 32 and 64 pixels the test removes too little: the street pan clip keeps 19%
  to 29%. At 256 pixels it removes too much: the hologram passes ITU-R with 24.2% at a balance
  limit of 1/4 and every rule set with 22% at 1/2, and the rifle fire loses a quarter to a third
  of its area. 96 and 128 pixels are between. The box has to be larger than the things that
  move and smaller than the things that flash, and in this footage both are a few degrees wide,
  so no side separates them fully.
- Balance limit. From 1/8 to 3/4 the motion goes down and the hologram goes down with it.
  At 1/2 the tracking shot passes with 15% and the hologram passes ITU-R too, with 23.8%. No
  limit passes the tracking shot and fails the hologram. The next section says why.
- Dense share. At 1/2 instead of 3/4 a pan across fine texture counts again as soon as it
  moves by one element a frame or more: the tracking shot keeps 52% to 56%. Without the rule
  reversing checkerboards pass.

The Trace agreement is 137 of 138, 48 of 52 and 172 of 176 for every row that was run through
the test suite: (128, 1/4, 3/4) and (128, 1/2, 3/4) in the build, and those two with (64, 1/4,
3/4) and (256, 1/4, 3/4) in the prototype.

### Why the motion test alone is not enough: a flash on moving content is undercounted

The hologram covers 42% to 46% of the frame at each of its seven transitions (308.017 s to
308.517 s, one every two frames). Only 20.6% of the pixels make all seven, and 30.5% make at
least six. The picture moves while it flashes, and its soft parts change by less than the
critical difference at some of the transitions, so a pixel misses one or two of them. A pixel
needs more than six. The per-pixel count of ADR 0045 gives 22% where the frames show twice
that.

Today the hologram fails with 32.7% under ITU-R and 35.5% under Ofcom, and it fails because
transitions of motion add the counts that are missing. Every test that removes motion removes
them again. With the limit of 1/4 the hologram still fails with 27.3% and 29.7% in the whole
film, 2.3 points over the limit. With 1/2 it passes with 22.2% and 24.0%.

The stroboscope file has the same case at a small scale. The LEDs of its circuit board flash
about seven times a second. In the window of WCAG at 0.9 s,
26% to 28% of the pixels fall and then rise at each flash (frames at 0.567, 0.700, 0.867,
1.000, 1.133, 1.300 and 1.433 s), and about 7% rise and 7% fall in the other frames from the
movement of the camera. The per-pixel count under the motion test gives 18.0% and the span
passes, where today it fails with 31.2%.

So the motion test needs a second part that counts a flash on moving content for what it
covers.

### Count a flash on moving content: two forms

Both forms add transitions only to pixels whose luminance moved in the direction of the flash
since the frame before. A pixel outside a flashing rectangle on a still background did not move,
so it gains nothing, and the area of a sharp flash on still content stays exact to the pixel.

Coarse detector. The mean luminance of the box around a pixel goes through the same
detector as the pixel. Where the mean makes a transition and the pixel moved the same way, the
pixel gets the transition.

Patch join. A box is a flashing patch for one direction when the transitions the motion
test kept in that direction outnumber those of the other direction by at least a share of the
box's pixels. Every pixel of the patch that moved the same way gets the transition.

The first round ran each form behind a motion test of (128, 1/2, 3/4), the values that looked
best before the second LED flash was found. "LED flash" is the WCAG area at 0.9 s of the
stroboscope file. The last three columns are harmless clips.

| Join box, share | Hologram* | Tracking shot* | Panel move* | LED flash at 0.9 s, WCAG | Street pan clip, Ofcom | Street pan clip, WCAG | Dark interior, WCAG |
| --- | --- | --- | --- | --- | --- | --- | --- |
| none | **34.3** / **36.9** | **60.3** / **63.1** | **26.6** / **30.1** | **31.2** | **31.9** | **81.0** | **43.7** |
| motion test only | 23.8 / **25.6** | 15.4 / 15.4 | 11.5 / 13.2 | not run | 2.4 | **26.4** | 21.5 |
| 32, 1/4 | **47.7** / **48.9** | **31.1** / **31.7** | **31.9** / **35.9** | **43.6** | not run | not run | not run |
| 32, 1/2 | **40.1** / **41.6** | 24.2 / 24.8 | 22.0 / **25.1** | **31.2** | not run | not run | not run |
| 32, 3/4 | **33.4** / **35.7** | 18.6 / 19.8 | 16.1 / 18.0 | 23.7 | 2.9 | **30.9** | **34.8** |
| 64, 1/4 | **52.6** / **53.1** | **28.9** / **28.4** | **28.0** / **32.9** | **54.9** | not run | not run | not run |
| 64, 1/2 | **44.6** / **46.0** | 18.0 / 18.2 | 16.5 / 18.3 | **34.2** | 2.8 | **30.4** | **37.9** |
| 64, 3/4 | **34.9** / **37.2** | 15.4 / 15.5 | 12.3 / 14.0 | 22.5 | 2.4 | **26.9** | 23.1 |
| 128, 1/4 | **55.3** / **55.1** | 23.9 / **25.2** | 22.9 / **25.3** | **79.7** | not run | not run | not run |
| 64, 1/2, step 10% | **39.9** / **40.7** | 17.1 / 17.2 | 15.5 / 17.4 | **29.5** | 2.7 | **29.5** | **34.7** |
| 64, 1/2, step 30% | **33.7** / **34.0** | 16.3 / 16.2 | 13.8 / 15.5 | 14.9 | 2.6 | **28.6** | **30.3** |
| coarse detector 16 | **32.2** / **34.6** | **52.9** / **55.6** | **25.5** / **28.3** | **35.7** | 22.5 | **76.7** | **40.9** |
| coarse detector 32 | **32.4** / **34.5** | **40.3** / **42.7** | 21.3 / 23.4 | 20.8 | 12.8 | **56.6** | **33.3** |
| coarse detector 64 | **34.1** / **36.0** | 22.0 / 24.6 | 15.9 / 17.4 | 23.4 | 3.7 | **29.6** | 23.5 |

- The coarse detector loses. At 16 and 32 pixels it brings the motion back (the tracking shot
  fails with 40% to 56%), and at 64 pixels it loses the LED flash.
- A share of 1/4 brings motion back: the panel move fails Ofcom with 25.3% to 35.9% at every
  box. A share
  of 3/4 loses the LED flash (22.5% and 23.7%).
- Asking the joined pixel for a step of its own (10% or 30% of its luminance) takes more from
  the hologram than from the motion, so the join asks for the direction only.

The patch join went on to the second round.

### The second LED flash moves the balance limit to 1/4

From 2.3 s to 3.0 s of the stroboscope file the LEDs flash about every three frames while the
hand that holds the camera moves. In WCAG's window at (1533, 608) the mean luminance goes 45.9,
56.4, 58.1, 49.9, 61.0, 54.1, 63.0, 66.0, 54.6, 67.0, 68.6, 61.1, 68.0 cd/m2 from frame to
frame. At each rise 24% to 28% of the window's pixels rise by the critical difference while 9%
to 19% fall. A balance limit of 1/2 asks for more than three times as many transitions one way
as the other and takes that for motion: the span passes WCAG with 14.8% (join of 64 pixels at
1/2). A limit of 1/4 asks for more than 5/3 and keeps it. Today the span fails with 57.5%, most
of which is the movement of the camera.

The flash covers about a quarter of the window at each transition, which is WCAG's limit, so
this flash is a small one. It is still a flash on the frames, and the rule for WCAG and the
Trace proposal in this work is that no flash span that fails today may be lost. So the second
round ran with a balance limit of 1/4.

### The join at a balance limit of 1/4: box and share

The motion test is (128, 1/4, 3/4) in every row. The LED flashes are in percent of WCAG's window.
The last column is new noise in blocks of 8 pixels at 960 x 540, under ITU-R.

| Join box, share | Hologram* | Tracking shot* | Panel move* | LED flash at 0.9 s, WCAG | LED flash at 2.3 s to 3.0 s, WCAG | Street pan clip, Ofcom | Street pan clip, WCAG | Car park, WCAG | Dark interior, WCAG | Noise of 8 pixel blocks |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| no join | **28.8** / **31.1** | **37.4** / **39.4** | 18.9 / 21.9 | 18.0 | **30.0** | 11.9 | **57.8** | 15.8 | **35.1** | **62.2** |
| 128, 1/4 | **60.9** / **61.0** | **45.2** / **48.1** | **28.3** / **33.1** | **83.4** | **75.9** | 15.5 | **66.7** | **38.7** | **58.2** | **68.9** |
| 128, 3/8 | **58.5** / **59.5** | **38.3** / **40.3** | 23.0 / 24.7 | **66.7** | **56.7** | 12.0 | **58.6** | 20.5 | **38.4** | **62.2** |
| **128, 1/2** | **53.5** / **54.5** | **37.4** / **39.4** | 21.1 / 22.5 | **48.2** | **41.8** | 11.9 | **57.8** | 16.3 | **35.0** | **62.2** |
| 128, 5/8 | **47.1** / **50.1** | **37.4** / **39.4** | 18.9 / 21.6 | **31.6** | **30.2** | 11.9 | **57.8** | 15.9 | **35.1** | **62.2** |
| 128, 3/4 | **39.8** / **43.5** | **37.4** / **39.4** | 18.7 / 21.6 | 18.1 | **30.2** | 11.9 | **57.8** | 15.8 | **35.1** | **62.2** |
| 32, 1/2 | **44.7** / **46.7** | **50.6** / **51.6** | **31.4** / **36.1** | **34.7** | **44.7** | 18.5 | **72.3** | **34.7** | **70.7** | **63.2** |
| 64, 1/2 | **49.5** / **51.3** | **39.5** / **41.7** | 24.9 / **28.0** | **38.1** | **41.2** | 12.6 | **60.4** | 24.3 | **55.4** | **62.2** |
| 96, 1/2 | **52.5** / **53.5** | **37.5** / **39.5** | 21.0 / 23.9 | **43.4** | **41.5** | 12.0 | **58.3** | 18.4 | **36.7** | **62.2** |
| 256, 1/2 | **57.8** / **59.7** | **37.4** / **39.4** | 18.8 / 21.5 | 18.0 | **30.2** | 11.9 | **57.8** | 16.1 | **35.1** | **62.2** |
| 64, 5/8 | **44.4** / **46.5** | **37.7** / **39.7** | 21.9 / 25.0 | **32.0** | **34.6** | 12.0 | **58.0** | 19.3 | **42.9** | **62.2** |

- Without a join the LED flash at 0.9 s passes (18.0%), and the hologram is 3.8 points over
  the limit on this excerpt.
- Box, at a share of 1/2. A join box smaller than the motion box adds area to motion that
  the motion test left in. At 32 pixels the panel move and the car park clip fail. At 64 pixels
  the panel move fails Ofcom (28.0%), the car park clip has 24.3%, and the dark interior rises
  from 35.1% to 55.4% of WCAG's window. At 96 pixels nothing changes its verdict. At 256 pixels
  the LED flash at 0.9 s passes again, because the flash covers less than half of such a box
  and no box is a patch.
- Share, in the motion box. At 3/4 the LED flash at 0.9 s passes. At 5/8 it fails by 6.6
  points and at 1/2 by 23.2. At 3/8 the panel move has 24.7% under Ofcom, 0.3 points under the
  limit, and at 1/4 the panel move and the car park clip fail.

The join of the candidate is the motion box with a share of 1/2. It is the lowest share that
adds under one point to any harmless stretch (the panel move goes from 21.9% to 22.5%), it is
two steps of an eighth from losing the LED flash, and it needs no box of its own. A box of 64
pixels with 5/8 was the runner-up. It ran over every whole file and kept every flash span too.
It lost because the panel move in the whole film had 24.7% under Ofcom, 0.3 points under the
limit, against 22.2% with the join in the motion box, and because it needs a box of its own. At 495 s to
499 s of the film the two differ by under 2 points: the runner-up fails ITU-R there with 25.9%
and 26.8%, the join in the motion box passes with 24.6% and 24.9%, and both fail Ofcom.

No join changes a result of ITU-R, Ofcom, ISO or WCAG on Trace's media: every verdict and every
area of the four is the same with and without it, so the areas at 24.81% and 25.19% of the frame
stay where they are. A join in front of the synchrony gate does change one verdict of the Trace
proposal (`trace24_30fps_area_combo01`, definition `01m90f008_01n10y001`, measured with a box
of 64 pixels and a share of 1/2), so the Trace proposal does not get the join. It does not need
it: its synchrony gate measures the area of one transition at one frame interval and has no
count per pixel to fall short.

## The candidate

Two steps on the transitions of one frame, after detection and before the admission rule of the
rule set. Both look at the same box, and neither keeps anything between frames.

```text
b = max(1, floor(128 * k))     # motion box; clipped to the frame; every position inside it
```

`k` is the scale of the frame of the
[analysis model](../architecture/analysis-model.md#flash-area) under the default viewing
condition.

Step 1, the motion test, for every rule set, on luminance transitions and on red transitions
separately:

```text
for a box with up rising and down falling transitions at frame f:
  dense         = 4 * (up + down) >= 3 * pixels of the box
  keeps rising  = dense or (up > down and 4 * (up - down) > up + down)
  keeps falling = dense or (down > up and 4 * (down - up) > up + down)

kept = some box that holds the pixel keeps the direction of its transition
```

A transition that is not kept starts no run and extends none. A frame whose transitions all go
one way loses nothing, so a uniform flash keeps every pixel, at its edges too. A dense box keeps
both directions because a pattern that reverses in place changes every pixel, while a pan across
the same pattern changes half of them or fewer.

Step 2, the join, for ITU-R, Ofcom, ISO, NHK/JBA and WCAG, on luminance transitions:

```text
for a box with up rising and down falling kept transitions at frame f:
  rising patch  = 2 * (up - down) >= pixels of the box
  falling patch = 2 * (down - up) >= pixels of the box

a pixel with no kept transition at f gets
  a rising transition  when L[f] > L[f - 1] and a rising patch holds it
  a falling transition when L[f] < L[f - 1] and a falling patch holds it
```

`L[f - 1]` is the luminance at the frame before, and a pixel joins nothing when that frame is
older than the lookback. Patches are found from the kept transitions before any pixel joins. A
pixel outside a sharp flash on a still background did not change, so it joins nothing, and the
areas of Trace's sets stay exact. The Trace proposal gets step 1 only. Scene changes under
NHK/JBA read the transitions as detected, before both steps.

## Why the candidate was not adopted

The motion test takes a box for motion when its rising and falling transitions balance and
under three quarters of its pixels change. Two kinds of content that flash do the same.

Lights in two groups that are lit in turn. Squares on a dark ground at 960 x 540, where the
box has 64 pixels. The squares of even columns and rows are lit for two frames, then those of
odd columns and rows, and so on: each square flashes 7.5 times a second, a quarter of the frame
goes dark while another quarter lights up, and half of the frame stays dark. Largest flash area
in percent of the frame, or of the window for WCAG:

| Side of a square | ITU-R, Ofcom, ISO today | candidate | WCAG today | candidate | Trace today | candidate |
| --- | --- | --- | --- | --- | --- | --- |
| 8 pixels, an eighth of the box | **50.0** | 0.0 | **50.0** | 0.0 | **fail** | pass |
| 16 pixels, a quarter | **50.0** | 0.0 | **50.0** | 0.0 | **fail** | pass |
| 32 pixels, half | **50.0** | 0.0 | **50.0** | 0.0 | **fail** | pass |
| 48 pixels, three quarters | **50.0** | **48.9** | **51.6** | **51.6** | **fail** | **fail** |
| 64 pixels, the box | **50.2** | **50.2** | **50.0** | **50.0** | **fail** | **fail** |
| 96 pixels | **50.0** | **50.0** | **53.2** | **53.2** | **fail** | **fail** |

Up to half the box every position of the box holds as many squares of one group as of the
other, so every transition is dropped. Each lit pixel still goes dark and light 7.5 times a
second, and no text exempts lights of that size: WCAG's exemption for fine balanced patterns
ends at 0.1 degree, and the squares of 32 pixels here are 1.9 degrees wide. With a dense share
of 1/2 the three scenes fail again with 50%, because half of every box changes. Lights that
cover less than half of a box would balance at that share too, by the rule; that was not run.

New noise in every frame in coarse blocks. The [noise section](#noise) has the table: blocks
of 2 and 4 pixels at 960 x 540, which are 4 and 8 pixels at 1920 x 1080, fail the five rule
sets of the command today and pass all five under the candidate.

One pair of frames cannot tell either from motion. A texture that moves by one element a frame
and a texture whose elements swap in place give the same two pictures. A test that could tell
them apart has to ask whether a shift explains the change, which is a motion estimate inside
the boxes that balance. It was not tried.
[Issue 67](https://github.com/martinfrancois/seizurecheck/issues/67) holds both cases as
acceptance cases, and two tests of `seizurecheck-core` assert that they fail.

### Margins on both sides

What must pass, and how far it is from failing:

| Case | Rule set | Area | Limit | Margin |
| --- | --- | --- | --- | --- |
| Street pan clip, the largest of the 24 harmless clips | Ofcom, ISO | 11.9% | 25% | 13.1 points |
| Street pan clip | ITU-R | 10.5% | 25% | 14.5 points |
| Car park clip, the nearest harmless clip that passes WCAG | WCAG | 16.3% | 25% | 8.7 points |
| Panel move at 48 s of the film, a harmless stretch | Ofcom, ISO | 22.2% | 25% | 2.8 points, thin |
| A man climbs past organ pipes at 497 s of the film, no flash | ITU-R | 24.9% | 25% | 0.1 points, thin. Ofcom and ISO fail it with 29.0% |

What must fail, and how far it is from passing:

| Case | Rule set | Area | Limit | Margin |
| --- | --- | --- | --- | --- |
| Hologram at 308 s of the film | ITU-R | 51.2% | 25% | 26.2 points (7.7 today) |
| LED flash at 0.9 s of the stroboscope file | WCAG | 48.2% | 25% | 23.2 points (6.2 today) |
| LED flash at 2.3 s to 3.0 s of the stroboscope file | WCAG | 41.8% | 25% | 16.8 points (32.5 today) |
| Lightning, stroboscope, rifle fire | all | over 70% | 25% | over 45 points |

Two margins are thin, and nothing was tuned to get either under the limit. The motion test
alone leaves the panel move at 21.9% under Ofcom on the excerpt, and the join adds 0.6 points.
The stretch at 497 s is a false alarm that passes one rule set by 0.1 points and still fails
two. The fight at 496 s, where thin beams cross the frame, has 24.6% under ITU-R and 30.2% under
Ofcom: it is 0.4 points from failing a rule set that fails it today, and the frames do not
settle which side is right.

### Neighbours of the three numbers of the motion test

The join is in place in every row, in the motion box of that row with a share of 1/2. The last
column is new noise in blocks of 8 pixels at 960 x 540, an eighth of the box of the candidate's
row, under ITU-R.

| Box, balance limit, dense share | Hologram* | Tracking shot* | Panel move* | LED flash at 0.9 s, WCAG | LED flash at 2.3 s to 3.0 s, WCAG | Street pan clip, Ofcom | Street pan clip, WCAG | Car park, WCAG | Dark interior, WCAG | Noise of 8 pixel blocks |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| none (today) | **34.3** / **36.9** | **60.3** / **63.1** | **26.6** / **30.1** | **31.2** | **57.5** | **31.9** | **81.0** | **65.4** | **43.7** | **100.0** |
| **128, 1/4, 3/4** | **53.5** / **54.5** | **37.4** / **39.4** | 21.1 / 22.5 | **48.2** | **41.8** | 11.9 | **57.8** | 16.3 | **35.0** | **62.2** |
| 128, 1/8, 3/4 | **55.9** / **57.0** | **50.4** / **53.5** | 23.9 / **27.0** | **52.3** | **52.7** | 24.7 | **78.5** | **36.3** | **41.3** | **96.1** |
| 128, 3/8, 3/4 | **50.5** / **51.5** | 23.6 / 24.8 | 18.2 / 19.2 | **45.3** | **26.1** | 5.9 | **41.1** | 7.6 | **29.6** | 4.2 |
| 128, 1/2, 3/4 | **48.3** / **49.0** | 15.4 / 15.4 | 15.7 / 16.6 | **43.7** | 14.1 | 2.4 | **26.4** | 4.0 | 21.8 | 0.0 |
| 64, 1/4, 3/4 | **51.7** / **53.6** | **56.8** / **59.6** | **30.6** / **33.9** | **38.8** | **51.7** | **26.1** | **77.0** | **53.3** | **58.4** | **98.1** |
| 96, 1/4, 3/4 | **53.3** / **54.3** | **45.2** / **48.3** | 24.5 / **27.7** | **43.8** | **45.8** | 19.4 | **69.8** | **31.1** | **36.7** | **87.3** |
| 160, 1/4, 3/4 | **54.6** / **55.7** | **28.3** / **29.1** | 17.0 / 18.6 | **48.7** | **31.6** | 9.1 | **50.0** | 11.4 | **37.0** | **27.4** |
| 192, 1/4, 3/4 | **54.3** / **56.0** | 19.3 / 19.6 | 13.5 / 14.4 | **29.2** | 22.6 | 5.1 | **27.8** | 10.4 | **37.8** | 5.4 |
| 256, 1/4, 3/4 | **53.2** / **55.2** | 8.2 / 8.7 | 11.1 / 12.4 | 16.3 | 16.1 | 0.2 | 3.8 | 5.6 | 23.3 | 0.0 |
| 128, 1/4, 1/2 | **53.2** / **54.4** | **56.3** / **59.2** | **25.1** / **28.3** | **46.2** | **46.9** | 20.2 | **80.7** | **56.0** | **41.1** | **99.9** |
| 128, 1/4, none | **53.7** / **54.6** | **29.4** / **29.3** | 18.4 / 19.2 | **48.5** | **41.8** | 9.4 | **41.1** | 16.3 | **35.0** | **62.0** |

- Box side. At 64 pixels the street pan clip fails Ofcom again (26.1%) and the car park clip
  fails WCAG. At 96 pixels the panel move fails Ofcom (27.7%) and the car park clip fails WCAG
  (31.1%). At 160 pixels everything on the list keeps its verdict, the tracking shot is 3.3 and
  4.1 points over the limit, and the second LED flash is 6.6 points over. At 192 pixels the
  tracking shot passes with 19.3% and 19.6%, and the second LED flash passes too, with 22.6%: a
  flash is lost. At 256 pixels both LED flashes pass (16.3% and 16.1%).
- Balance limit. At 1/8 the street pan clip has 24.7% under Ofcom, the panel move fails
  Ofcom and the car park clip fails WCAG. At 3/8 the tracking shot passes Ofcom by 0.2 points
  (24.8%) and the second LED flash fails WCAG by 1.1 points (26.1%). At 1/2 the tracking shot
  passes with 15.4% and the second LED flash passes with 14.1%: the flash is lost.
- Dense share. At 1/2 a pan across fine texture counts again as soon as it moves by one
  element a frame: the tracking shot has 56.3% and 59.2%, the panel move fails, the car park
  clip fails WCAG with 56.0%, and noise of single pixels fails ITU-R with 99.8%. Without the
  rule, checkerboards with squares of 2, 8 and 32 pixels that reverse in place pass every rule
  set with 0.0% at 960 x 540. At 3/4 they fail.

One bound on the box comes from the rules. The smallest square that can break an area limit at
1920 x 1080 has a side of 147.7 pixels under WCAG (a quarter of its window of 341 by 256
pixels), 208 pixels under the Trace proposal and 720 pixels under the broadcast rule sets. With
a box of 128 pixels every pixel of such a flash lies in a box that is entirely inside the
flash, so nothing that moves beside it can balance it away. Boxes of 160 pixels and more give
that up for WCAG.

### The tracking shot, and what passing it costs

The tracking shot at 271 s to 282 s of the film has no flash and still fails ITU-R, Ofcom and
ISO, with 37.3% and 39.3% in the whole film against 60.3% and 63.1%
today. Railings, doors and window frames about as wide as the box pass at more than a box a
frame, so most boxes see one direction only.

Four settings pass it. Each is measured on the excerpts:

| Setting | Tracking shot* | What it costs |
| --- | --- | --- |
| Balance limit 3/8 | 23.6 / 24.8 | It passes Ofcom by 0.2 points, and the second LED flash stays a failure by 1.1 points (26.1%). Noise in blocks of an eighth of the box passes |
| Balance limit 1/2 | 15.4 / 15.4 | The second LED flash passes WCAG with 14.1% |
| Box 192, join in the same box | 19.3 / 19.6 | The second LED flash passes WCAG with 22.6% |
| Box 192, join in a box of 64 pixels at 5/8 | 20.4 / 20.7 | The second LED flash stays a failure by 2.8 points (27.8%) and the first by 6.4 (31.4%). Noise in blocks of an eighth of the box of 128 passes. The bound of 147.7 pixels is given up |

Two of the four lose a flash that fails today. The other two keep every flash that was measured,
with margins of 0.2 to 2.8 points on one side or the other, and both let noise in blocks of an
eighth of the box pass (4.2% and 5.4% of the frame, where (128, 1/4, 3/4) fails it with 62.2%).
Margins that small are inside or near the 2.3 points by which an excerpt differs from its whole
file, and neither setting ran over the whole files. With (128, 1/4, 3/4) every harmless clip
with a verdict passes the broadcast rule sets with 13.1 points to spare and both LED flashes
fail by 16.8 points and more. So the candidate keeps the tracking shot as a false alarm.

## Real footage before and after

### The harmless clips

Largest luminance flash area in percent of the frame (ITU-R, Ofcom, ISO) or of the window
(WCAG), from whole files.

| File | ITU-R before | after | Ofcom and ISO before | after | WCAG before | after | Trace before | after |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `arctic-ice-graphics-50fps.webm` | 0.0 | 0.0 | 0.0 | 0.0 | 0.3 | 0.0 | pass | pass |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | 2.9 | 2.5 | 3.2 | 2.8 | **29.3** | **28.2** | **fail** | **fail** |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 0.9 | 0.9 | 1.1 | 1.4 | 13.1 | 13.9 | pass | pass |
| `big-buck-bunny-meadow-1080p60.mp4` | 5.5 | 1.9 | 5.6 | 1.9 | **43.4** | **25.6** | **fail** | **fail** |
| `bird-720p.webm` | 0.8 | 0.1 | 0.8 | 0.1 | 16.8 | 2.3 | pass | pass |
| `bouncing-beach-ball.png` | 0.8 | 1.1 | 0.8 | 1.1 | 11.8 | 14.7 | pass | pass |
| `car-park-portrait-25fps.mpg` | 17.0 | 3.8 | 18.5 | 5.7 | **65.4** | 16.3 | pass | pass |
| `dog-cart-1947-4x3.mpg` | no verdict | | | | | | | |
| `fence-line-prairie.webm` | 0.0 | 0.0 | 0.0 | 0.0 | 0.1 | 0.1 | pass | pass |
| `iss-lab-interlaced-sd.mpg` | 0.3 | 0.3 | 0.2 | 0.2 | 1.2 | 1.2 | pass | pass |
| `jwst-structure.gif` | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass |
| `lucy-dinkinesh-approach-10fps.mp4` | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass |
| `lucy-dinkinesh-approach.avif` | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass |
| `lucy-spacecraft-portrait.mp4` | 4.0 | 0.0 | 5.3 | 0.0 | 1.1 | 0.0 | pass | pass |
| `sea-waves-pier.webm` | 4.7 | 0.2 | 4.7 | 0.1 | **32.7** | 2.2 | pass | pass |
| `simple-animated-clock.webp` | 0.0 | 0.0 | 0.0 | 0.0 | 0.3 | 0.2 | pass | pass |
| `sintel-cave-dark.mkv` | 0.2 | 0.1 | 0.3 | 0.1 | 3.2 | 1.2 | pass | pass |
| `sintel-credits-slow-fade.mkv` | 1.8 | 0.0 | 2.3 | 0.0 | 5.7 | 0.0 | pass | pass |
| `tears-of-steel-bridge-daylight.mov` | 0.8 | 0.1 | 0.8 | 0.2 | 7.5 | 2.2 | pass | pass |
| `tears-of-steel-credits-crawl.mov` | **34.8** | 0.0 | **37.8** | 0.0 | **47.8** | 0.2 | pass | pass |
| `tears-of-steel-dark-interior.mov` | 4.2 | 3.1 | 5.5 | 3.9 | **43.7** | **35.0** | pass | pass |
| `tears-of-steel-street-pan.mov` | **26.6** | 10.5 | **31.9** | 11.9 | **81.0** | **57.8** | **fail** | **fail** |

Under ITU-R, Ofcom and ISO the two clips that failed pass, and no clip fails. Under WCAG three
of the seven failures go (credits crawl, car park, sea waves) and four stay. Under the Trace
proposal the same four clips fail as today. The two clips of 3840 x 2160 pass the four rule
sets before and after: the forest clip has 2.0% under Ofcom and 9.0% of WCAG's window (2.7% and
11.3% today), the Cosmos Laundromat clip 0.1% and 0.7% (1.3% and 6.8%).

What the frames show for each failure that stays:

- Street pan, WCAG and Trace. Railings, a white bicycle, white door frames and dark doors
  pass through WCAG's window while the camera follows a man. Under the Trace proposal bands 20
  to 40 pixels wide along door and window frames rise and fall together. No flash. Each thing
  that passes is larger than the motion box, so its edge is no balanced motion.
- Dark interior, WCAG. Dark outlines of studio lamps pass a pale wall under a fast camera
  move. No flash. The outlines are larger than the box.
- Fade to black, WCAG and Trace. An arm and a stalk, a cut to a tree, an arrow that enters
  and a leaf fill WCAG's window within a second. Under the Trace proposal sun flecks on bark
  count. No flash.
- Meadow, WCAG and Trace. A butterfly beats its wings above the rabbit's head, inside
  WCAG's window. It has 25.6% of the window, 0.6 points over the limit, against 43.4% today.
  This is the case WCAG's rule is written for: a small thing that goes light and dark several
  times a second and fills a quarter of the 10 degree field. Whether a butterfly should fail is
  a question for the rule, not for the measurement.
- Forest, Trace. A swinging branch and a bird: 0.4% of the frame against 1.1% today. Any
  admitted area fails under the proposal.

By the letter of WCAG and of the Trace proposal each of these fails: the pixels counted go
lighter and darker by more than the limits, more than three times in a second, over more than
the area allowed. No viewer would call any of them but the butterfly a flash, so they are false
alarms that the motion test does not reach.

`dog-cart-1947-4x3.mpg` gets no verdict from the command
([issue 38](https://github.com/martinfrancois/seizurecheck/issues/38)). In the prototype, with the
motion test alone, it has 3.4% under Ofcom and 35.7% of WCAG's window.

### NHK/JBA on the harmless clips

The command does not offer NHK/JBA yet
([issue 41](https://github.com/martinfrancois/seizurecheck/issues/41)), so the build had a switch
for it. Today 2 of the 23 clips with a verdict fail it, the same two as under
ITU-R: the credits crawl with 34.8% of the frame and the street pan clip with 26.6%. With the
candidate all 23 pass. The largest area is the street pan clip with 10.5%, and the car park
clip has 3.9% against 17.0% today. No clip gets a warning before or after, and the scene-change
rule, which reads the transitions as detected, fails no clip before or after.

### The footage that flashes

Whole files, largest area.

| File | ITU-R before | after | Ofcom and ISO before | after | WCAG before | after | Trace before | after |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `Lightningblackout1.webm` | **74.1** | **82.3** | **78.1** | **85.1** | **100.0** | **100.0** | **fail** | **fail** |
| `Arm-Stroboscope_RaumZeitPiraten.mp4` | **77.3** | **89.8** | **80.1** | **91.6** | **100.0** | **100.0** | **fail** | **fail** |
| `DOD_100849516-720x406-800k.mp4` | 8.2 | 17.8 | 8.8 | 19.4 | **66.8** | **99.9** | **fail** | **fail** |
| `Lightningstorm01.webm` | **78.6** | **88.4** | **90.3** | **97.0** | **100.0** | **100.0** | **fail** | **fail** |
| `tears_of_steel_720p.mov` | **85.6** | **90.7** | **88.6** | **92.3** | **100.0** | **100.0** | **fail** | **fail** |

On the lightning files, the stroboscope file and the night-vision file no span that fails
today under any rule set is lost: every failing span of today overlaps a failing span of the
candidate. A span that overlaps can be shorter. WCAG's span at 1.93 s to 3.43 s of the
stroboscope file becomes 2.70 s to 3.37 s: the first series of LED flashes ends at 1.43 s and
the second starts at 2.3 s, and between them the frames show the lit LED under a moving camera.
In the film, spans stop failing, and each was looked at on frames. The rule for the work was
that no span whose frames show a flash is lost. Spans that
are new, and the spans of the film that are lost:

| File | Rule set | New span | Area before and after | What the frames show |
| --- | --- | --- | --- | --- |
| Stroboscope | ITU-R | 23.30 s to 26.80 s, in three pieces | 22.2% to 27.6% | The stroboscope, lit in every other frame |
| Stroboscope | Ofcom, ISO | 23.07 s to 26.90 s | 23.7% to 29.4% | The same |
| Stroboscope | Ofcom, ISO | 41.90 s to 42.80 s, in four pieces | 15.4% to 25.7% | The stroboscope lights a hand and a keyboard in some frames and not in others. ITU-R passes with 24.1% |
| Night vision | WCAG | 187.05 s to 187.39 s | 29.6% of the window | Rifle shots: the image intensifier brightens the sky at each shot |
| Night vision | WCAG | 211.98 s to 212.58 s | 57.3% of the window | Two flares burn unevenly, and the picture dims and brightens with them |
| Tears of Steel | Ofcom, ISO | 495.04 s to 495.08 s | 25.7% | Robots fight, a beam crosses the frame twice in a second. 0.7 points over the limit |
| Tears of Steel | WCAG | 572.79 s to 573.17 s | 36.8% of the window | A whip of the camera across wreckage, no flash. A false alarm that is new |

WCAG and the Trace proposal fail the stroboscope file at the places of the first three rows
today, and the Trace proposal fails the night-vision file at 187.05 s. The span at 211.98 s of
that file fails under no rule set today: it is a new failing scene, and its frames show light
that changes. None of the five rows adds a failing file.

Spans of the film that fail today and pass under the candidate, all looked at on frames:

- ITU-R, Ofcom, ISO. The panel move at 48.3 s, the end of the tracking shot at 283.5 s, the
  span at 500.3 s and the credits crawl from 656.1 s: motion. Under ITU-R also 496.3 s and
  497.3 s, which the next section describes and which still fail Ofcom and ISO.
- WCAG, 19 spans. None shows a flash. Camera moves across things with strong contrast:
  88.6 s (lamps seen through a scope), 160.3 s and 162.2 s (a rope and feet on a roof), 175.0 s
  (a man beside a wall), 331.0 s to 336.8 s (roofs seen through a drifting scope, 80.8% of the
  window today), 452.2 s, 461.1 s and 461.8 s (a robot arm beside a man), 523.8 s (robots),
  713.3 s (a pile of robots). Graphics that move: 53.4 s and 542.1 s (holographic panels),
  604.8 s and 605.4 s (drawings in the end titles), 652.5 s to 697.0 s (the credits crawl).
  At 210.3 s points of light pass through the window while the camera tilts and a grid fades
  in. At 439.4 s one muzzle flash and a cut are followed by debris in front of a sky: one
  flash, not more than three. At 571.6 s a small glow is followed by a fast tilt. In these
  three the light changes once, and the other transitions that failed today came from motion.
- Trace proposal, 2 spans. 52.0 s is a cut between two shots of holographic panels, with
  0.0% of the frame today. 458.8 s is a robot arm that moves beside a man, with 0.8%.

## Tears of Steel span by span

Largest area in each span of the whole film, ITU-R / Ofcom in percent of the frame.

| Span | What the frames show | Today | Candidate |
| --- | --- | --- | --- |
| 47 s to 50 s | A camera move past glowing panels, no flash | **25.9** / **29.5** | 20.9 / 22.2 |
| 271 s to 282 s | The tracking shot along a street, no flash | **60.3** / **63.1** | **37.3** / **39.3** |
| 283 s to 285 s | The end of the tracking shot, no flash | 23.6 / **26.4** | 7.6 / 9.3 |
| 307 s to 310 s | A hologram that flashes every two frames | **32.7** / **35.5** | **51.2** / **52.4** |
| 464 s to 467 s | A robot fills the frame in front of a bright window, under a shaking camera | **42.3** / **46.2** | **47.1** / **50.9** |
| 468 s to 474 s | Robots fight between columns in front of a bright background, under a shaking camera | **85.6** / **88.6** | **90.7** / **92.3** |
| 491 s to 494.5 s | Muzzle flashes of a rifle | **72.3** / **76.6** | **78.5** / **83.7** |
| 494.5 s to 497 s | Robots fight: thin beams in about one frame in four, sparks, fast moves | **28.6** / **32.7** | 24.6 / **30.2** |
| 497 s to 499 s | A man climbs a rope past organ pipes, no flash | **34.4** / **40.6** | 24.9 / **29.0** |
| 499.5 s to 501 s | A fast move and a cut, no flash | 22.9 / **27.2** | 17.0 / 20.2 |
| 655 s to 696 s | The credits crawl, no flash | **38.4** / **41.3** | 0.0 / 0.0 |

The real-footage page left six spans unsettled, because contact sheets could not tell how much
of each failure was a flash. The frames and the motion test together say:

- 48.3 s, the panel move. Motion. The panels glow steadily and the camera moves past them.
  The span passes with 20.9% and 22.2%, 2.8 points under Ofcom's limit.
- 465.5 s to 466.4 s and 469.0 s to 473.6 s. These stay failures, with 47.1% to 92.3%. No
  light source flashes in them. Robots as large as the frame cover and uncover a bright
  background several times a second under a shaking camera, so most of the picture goes light
  and dark. Each thing that moves is far larger than the motion box, and the motion test leaves
  it in. The frames can't say whether a viewer is at risk from it, and the candidate does not
  decide it.
- 496.0 s to 496.7 s. A mix. Thin beams cross the frame in about one frame in four, sparks
  fly, and robots and camera move fast. It passes ITU-R with 24.6%, 0.4 points under the limit,
  and fails Ofcom and ISO with 30.2%. This margin is thin, and nothing was tuned towards it.
- 497.2 s to 498.4 s. Motion: a man climbs a rope in front of organ pipes while the camera
  rises, then a cut. It passes ITU-R with 24.9%, 0.1 points under the limit, and still fails
  Ofcom and ISO with 29.0%. It is a false alarm that stays under two rule sets, and the pass
  under the third is thin.
- 500.3 s. Motion and a cut. It passes with 17.0% and 20.2%.

Under Ofcom and ISO one short span is new, 495.04 s to 495.08 s, inside the fight that fails
from 495.67 s on: a beam crosses the frame twice within the second before it.

## Generated scenes

75 frames of 960 x 540 at 30 frames per second, written without loss and run through the build.
At this size the motion box has a side of 64 pixels. "v" is the speed in pixels a frame. The
column on the right says which rule decides.

| Scene | ITU-R, Ofcom, ISO before | after | WCAG before | after | Trace before | after | What decides |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Pan across blocks of 8 pixels, v1 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v2 | 2.1 | 0.0 | 7.2 | 0.0 | pass | pass | balance limit |
| v4 | **68.2** | 0.0 | **85.6** | 0.0 | pass | pass | balance limit |
| v8 | **100.0** | 0.0 | **100.0** | 0.0 | **fail** | pass | balance limit |
| v16 | **100.0** | 0.2 | **100.0** | 3.5 | **fail** | pass | balance limit |
| v32, four blocks a frame | **100.0** | **27.6** | **100.0** | **69.2** | **fail** | pass | as new noise: balance limit, by chance |
| Pan across blocks of 32 pixels, v1 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v2 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v4 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v8 | 2.6 | 0.3 | **29.7** | 4.1 | pass | pass | balance limit |
| v16 | **69.5** | **46.9** | **100.0** | **99.5** | pass | pass | box side |
| v32 | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | box side |
| Pan across blocks of 128 pixels, v4 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v16 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v32 | 1.6 | 1.6 | **37.6** | **37.6** | pass | pass | box side |
| v64 | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | box side |
| Stripes of 8 pixels a period, v2 (1/4 period) | **100.0** | 0.0 | **100.0** | 0.0 | **fail** | pass | balance limit |
| v8 (a whole period) | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | nothing changes |
| v16 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | nothing changes |
| Stripes of 32 pixels a period, v2 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v8 (1/4 period) | **100.0** | 0.0 | **100.0** | 0.0 | **fail** | pass | balance limit |
| v16 (1/2 period, a reversal) | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | dense share |
| Stripes of 128 pixels a period, v2 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v8 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v16 (1/8 period) | **100.0** | **100.0** | **100.0** | **100.0** | pass | pass | box side |
| Text crawl, v1 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v2 | 0.0 | 0.0 | 0.1 | 0.0 | pass | pass | count of runs |
| v4 | 15.9 | 0.1 | **27.3** | 1.0 | pass | pass | balance limit |
| Disc that crosses, v8 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| v32 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | count of runs |
| Shake over blocks of 8 pixels, 1 pixel | 6.2 | 0.0 | 7.4 | 0.5 | pass | pass | balance limit |
| 3 pixels | 18.6 | 0.1 | 21.8 | 1.6 | pass | pass | balance limit |
| 8 pixels | **49.5** | 0.2 | **57.1** | 4.3 | **fail** | pass | balance limit |
| Shake over blocks of 32 pixels, 1 pixel | 1.5 | 1.4 | 2.8 | 2.6 | pass | pass | balance limit |
| 3 pixels | 4.6 | 4.1 | 8.4 | 7.8 | pass | pass | balance limit |
| 8 pixels | 12.2 | 11.1 | 22.4 | 20.9 | pass | pass | balance limit |
| Pan across blocks of 8 pixels, v4, with a flash of the whole frame | **95.0** | **96.8** | **99.9** | **99.9** | **fail** | **fail** | one direction in every box |
| Pan across blocks of 32 pixels, v8, with a flash | **76.3** | **98.3** | **100.0** | **100.0** | **fail** | **fail** | one direction in every box |
| with a weaker flash | **76.3** | **98.3** | **100.0** | **100.0** | **fail** | **fail** | one direction in every box |
| Text crawl, v2, with a flash | **99.9** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | one direction in every box |
| Flashing square of 300 pixels, still | 17.4 | 17.4 | **100.0** | **100.0** | **fail** | **fail** | one direction in every box |
| moving at v4 | 18.5 | 18.5 | **100.0** | **100.0** | **fail** | **fail** | one direction in every box |
| moving at v16 | 22.0 | 22.0 | **100.0** | **100.0** | **fail** | **fail** | one direction in every box |
| Stripes of 32 pixels that switch off every two frames, still | **50.0** | **50.0** | **52.9** | **52.9** | **fail** | **fail** | one direction in every box |
| drifting at v4 | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | one direction in every box |
| Stripes of 32 pixels that reverse every two frames, still | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | dense share |
| drifting at v4 | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | dense share |
| Checkerboard of 2 pixels that reverses | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | dense share |
| Checkerboard of 8 pixels that reverses | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | dense share |
| Checkerboard of 32 pixels that reverses | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | dense share |
| Checkerboard of 64 pixels that reverses | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | dense share |
| Checkerboard of 128 pixels that reverses | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | dense share |
| Checkerboard of 256 pixels that reverses | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | dense share |

A flashing square of 300 pixels is 17.4% of the frame, so it passes the broadcast rule sets
before and after, still and moving. A pan across blocks half the box wide fails from a quarter
of the box a frame, and a pan across blocks twice as wide as the box fails WCAG at half a box a
frame and every rule set at a box a frame: those are the fast motion of large things that the
motion test leaves in.

## Noise

seizurecheck's own test `new_noise_in_every_frame_passes_under_wcag` shows 40 frames of white noise
of single pixels at 1920 x 1080 and expects a failure under ITU-R and a pass under WCAG. With
the motion test ITU-R would pass too: half of the pixels change at each frame, as many up as
down, in every box. Of the tests seizurecheck had before this work it is the one whose verdict the candidate changes.

Step 1 has evidence that such noise is no flash under ITU-R. Annex 3 of BT.1702-3 lists a
spatial filter whose purpose is to "reduce spurious detection due to noise and fine patterns".
Harding FPA counts transitions "after compensation for motion and noise". WCAG names white noise
as its example of a fine balanced pattern. The test's expectation reads the rule by the letter
where the same text names a step against it.

The evidence covers fine noise. The motion test passes more than that, and no text covers the
rest:

| Block side at 960 x 540 | Share of the motion box side | ITU-R, Ofcom, ISO before | after | WCAG before | after | Trace before | after |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 1/64 | **99.9** | 0.0 | **54.5** | 0.0 | **fail** | pass |
| 2 | 1/32 | **99.9** | 0.0 | **100.0** | 0.0 | **fail** | pass |
| 4 | 1/16 | **100.0** | 0.0 | **100.0** | 0.7 | **fail** | pass |
| 8 | 1/8 | **100.0** | **62.2** | **100.0** | **81.7** | **fail** | **fail** |
| 16 | 1/4 | **100.0** | **97.0** | **100.0** | **100.0** | **fail** | **fail** |
| 32 | 1/2 | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** |
| 64 | 1 | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** |
| 128 | 2 | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** |

Noise in blocks up to a sixteenth of the motion box passes the five rule sets, and noise in blocks
of an eighth of the box and more fails. At 1920 x 1080 that is 8 pixels and 16 pixels. The
blocks that pass include sizes above WCAG's own exemption, which ends at 0.1 degree (3.41 pixels
at 1920 x 1080). The reason is the test, not a source: a pan across a texture of such blocks at
a block a frame or more makes the same frames as new noise does, and nothing that looks at one
pair of frames can tell them apart. A dense share of 1/2 would fail the noise and also the pan.
The blocks of 2 and 4 pixels here, 4 and 8 pixels at 1920 x 1080, are one of the two reasons the
candidate was not adopted.

`noise_that_inverts_at_every_frame_passes_under_wcag` keeps its verdicts: every pixel changes,
so every box is dense.

## Trace's test media and seizurecheck's own tests

A build of the candidate in `seizurecheck-core` ran the whole test suite of the crate.

- Trace's sets keep their agreement: 137 of 138 for the broadcast rule sets, 48 of 52 for WCAG
  and 172 of 176 for the Trace proposal. The twelve rebuilt videos keep their verdicts.
- The pinned digests of the results on Trace's media cover every verdict, failure, warning,
  area, window and list of interpretations. With the two new interpretations left out of the
  lists, all six digests are the pinned ones. So nothing on Trace's media changes but the lists
  of interpretations: the motion test dropped a transition or a pixel joined on some videos, and
  no number moved. The digest of WCAG is the same even with them, so on the videos of WCAG's
  sets neither step did anything.
- Of the tests seizurecheck had before this work, one changes its verdict under the candidate: the
  noise test above. The two acceptance tests added with this page fail under it too. The pinned digest of
  the generated content changes too, because that content holds a quarter of noise and a
  quarter of moving squares. Every other test passes as it was.

## Cost

Per frame and per detection stage the motion test fills two integral images (rising and falling
transitions) and, for each direction, marks the pixels that a keeping box covers. The join does
the same once more on the kept transitions and reads the luminance of the newest frame and of
the frame before, which the lookback already holds. All of it is linear in the number of pixels
and independent of the box side. Nothing is kept between frames.

Per pixel the steps need one byte per detection stage for the kept transitions of the frame and
one byte per detection stage and join for the joined ones, and they share the three integral
images the windows already use. With the five rule sets of the command that is 5 bytes per
pixel more on sRGB content and 8 more on SDR video and on PQ and HLG content.

The time per frame and the peak memory were not measured.

## What a second design starts from

[Issue 37](https://github.com/martinfrancois/seizurecheck/issues/37) stays open, and
[issue 67](https://github.com/martinfrancois/seizurecheck/issues/67) holds the two cases a reading
has to keep failing.

The first point below was built and measured afterwards:
[motion, second attempt](motion-second-attempt.md). It was not adopted either
([ADR 0156](../adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md)).

- Lights lit in turn and coarse noise: inside a box that balances, a test whether a shift of
  bounded size explains the change would tell a pan from both. Motion compensation by block
  matching lost as a step before detection; used only inside balanced boxes it was not tried.
  The search radius against the size of the elements decides what such a test can tell apart: a
  checkerboard that moves by one square a frame and one that reverses in place are the same
  pictures.
- Fast motion of large things: the tracking shot of the film, the four harmless clips that
  still fail WCAG, and a pan across blocks half the box wide at a quarter of the box a frame.
  A dense crowd or foliage under a fast camera move changes more than three quarters of a box
  and is kept by the dense share, while lights lit in turn change half of it.
- The balance limit and the box: (128, 1/4) keeps a false alarm and both LED flashes by a wide
  margin. Two settings pass the tracking shot and keep both flashes by 0.2 to 2.8 points,
  inside or near what an excerpt differs from its whole file.
- The join: the area of a soft flash grows, with no text for or against, and motion that the
  test leaves in gains area. A share of 3/8 changes no verdict of the cases it ran on against
  1/2 and was not run over the whole files. A share of 5/8 leaves the LED flash at 0.9 s 6.6
  points over WCAG's limit.
- The box follows the frame, not a stated viewing condition. No footage with a stated viewing
  condition was measured.
- Red transitions get the motion test and no join. No footage here has a red flash on moving
  content.
- [Issue 52](https://github.com/martinfrancois/seizurecheck/issues/52), motion in the pattern
  check, is not covered. The pattern check classes motion by the flips of stripes, and nothing
  here carries over without a second design.
