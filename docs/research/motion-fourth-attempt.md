# Motion, fourth attempt: a flash measured on a region

Measured on 2026-11-29 for [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37) and
[issue 300](https://github.com/martinfrancois/seizurecheck/issues/300), after three readings were not
adopted: a balance test in boxes ([ADR 0140](../adr/0140-motion-stays-in-the-flash-count.md)) and
two that look for the shift of the picture
([ADR 0156](../adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md),
[ADR 0178](../adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md)). This attempt
looks for no shift. It asks whether a flash should be measured on the luminance of a region instead
of a pixel. Under scrolling text a pixel alternates, and the mean of a region several lines tall
barely changes. A flash over a quarter of the screen changes the mean of every region inside it.

Two readings were measured, each with a prediction written before the run. Neither was adopted:
[ADR 0288](../adr/0288-a-flash-measured-on-a-region-is-not-adopted.md). Nothing was built into
seizurecheck.

- Reading A puts the region in place of the pixel, in three forms. At every region size that
  passes the credits crawl, lights of 4 pixels lit in turn pass too.
- Reading B adds the region to the pixel, for a flash that moves. Every region width that fails
  the moving patch of issue 300 also fails four areas lit in turn, which seizurecheck passes under
  ITU-R, Ofcom and ISO (provisional) on the authority of Trace's lists
  ([ADR 0045](../adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md)).

## How it was measured

Outside seizurecheck, on a copy of the ITU-R luminance flash count written with numpy. The copy
follows [the analysis model](../architecture/analysis-model.md): light from the BT.1886 curve with
white at 200 cd/m2, a transition as a new high or low that reaches 20 cd/m2 with the darker state
below 160, measured against the frames at most 66 ms old and the one before them, runs of one
direction counted once, more than six runs within a second, and the flash area as the pixels over
that limit. The copy is not in the repository, so no figure on this page can be run again from
it. Each reading is defined below so that it can be rebuilt. It ran on Python 3.13 with numpy
2.5.5 and read the frames through the `ffmpeg` command of FFmpeg 8.1.3, with the BT.601 matrix
for the 1,280 by 534 clips, which carry no colour tags.

The copy was checked against seizurecheck at `7e181e9b` before any reading ran:

| Clip | seizurecheck, ITU-R | the copy |
|---|---|---|
| `tears-of-steel-credits-crawl.mov` | 254,055 pixels, 37.17% | 254,173 pixels, 37.19% |
| `tears-of-steel-street-pan.mov` | 245,357 pixels, 35.90% | 245,375 pixels, 35.90% |

Every area on this page is the largest ITU-R flash area as a share of the frame, in percent. Bold
is over the limit of 25%. Region sizes are pixels of a 1920 by 1080 frame. The two harmless clips
and the hologram are 1,280 pixels wide, so a region of 24 is 16 of their pixels. The generated
scenes are 768 by 512 and stand for a part of a 1920 by 1080 frame at its own pixel size: their
squares, blocks and regions are counted in pixels, and nothing is scaled.

## Reading A: the region in place of the pixel

Three forms, at 13 sizes `S` from 1.5 to 128:

- **Box.** The mean of the `S` by `S` box around a pixel takes the place of its luminance.
- **Grid.** The frame is averaged on fixed cells of side `S`. A cell over the limit counts with
  all its pixels. This is what an analyser that works at a lower resolution does.
- **Gate.** Pixels are counted as today, and a transition of a pixel counts only when the box
  mean around it has a transition in the same direction at the same frame. The edge of a
  flashing area stays where it is.

The first prototype measured the box form at four sizes on four inputs and stopped
([motion prototype](motion-prototype.md)). The balance test of ADR 0140 is the gate form with
another statistic. Neither was run against lights lit in turn at each size.

The inputs: the credits crawl and the street pan of Tears of Steel, seconds 304 to 312 of the
film with its hologram, and generated scenes of 768 by 512 at 30 frames a second. Lights lit in
turn are squares of side `s` in two or three groups in a checkerboard, one group white for two
frames, then the next. New noise is a new picture of black and white blocks every frame. The two
rectangles of 381 by 256 and 387 by 256 are 24.81% and 25.19% of the frame and are white for two
frames, black for two.

Predicted beforehand: no `S` qualifies, because the mean of a box that is a multiple of `2s` wide
is the same whichever group is lit, so squares of 4 pass from `S` = 8 and squares of 8 from
`S` = 16, and the credits need `S` of 16 or more.

The rows that decide:

| Form | `S` | Credits crawl | Street pan | Hologram | Lights, squares 4 | Lights, squares 8 | Lights, 3 groups, squares 16 | Noise, blocks 4 | Rectangle 24.81% |
|---|---|---|---|---|---|---|---|---|---|
| today | | **37.2** | **35.9** | **41.1** | **50.0** | **50.0** | **33.3** | **100.0** | 24.8 |
| box | 16 | **35.2** | 22.1 | **35.6** | 2.6 | 3.5 | **76.2** | **99.8** | **25.9** |
| box | 24 | 0.9 | 17.1 | **35.3** | 1.6 | **47.8** | **81.4** | **94.6** | **26.4** |
| grid | 24 | 0.7 | 16.9 | **36.1** | 0.0 | **50.8** | **100.0** | **97.8** | **25.8** |
| gate | 8 | **28.4** | **28.7** | **33.2** | 0.8 | **49.2** | **33.2** | **88.4** | 24.8 |
| gate | 12 | 22.5 | 22.2 | **31.0** | 0.1 | **46.2** | **33.0** | **58.1** | 24.8 |
| gate | 16 | 7.6 | 18.1 | **29.8** | 0.8 | 1.8 | **33.0** | **33.8** | 24.8 |
| gate | 24 | 0.1 | 12.4 | **28.4** | 0.7 | 0.1 | **32.5** | 10.0 | 24.8 |

What the full table of 13 sizes shows:

- The credits pass from `S` = 24 in the box and grid forms and from 12 in the gate form. The
  street pan passes from 16 and from 12.
- Lights in two groups with squares of 4 pass at `S` = 8 and at every size from 16 in all three
  forms. At 12 they pass in the gate form only. So at every size that passes the credits, they
  pass. The prediction that no size qualifies held. Its detail did not: squares of 4 fail again
  at 12 in the box and grid forms, and squares of 8 at 24.
- The gate form at 12 comes closest. It keeps the rectangles, the hologram, squares of 8, three
  groups and both noises, and it puts the two harmless clips 2.5 and 2.8 points under the limit.
  It passes squares of 4. One size larger, squares of 8 pass.
- The box and grid forms move the edge of every flashing area. The rectangle of 24.81% is over
  the limit from `S` = 4 in the box form and reaches 33.3% at 128.
- The first prototype measured the credits at 22.5% with a box of 16, under Ofcom on an older
  commit. Here the box form gives 35.2% at 16. The difference was not traced. The area falls
  from 57.8% at 12 to 0.9% at 24, so a small difference in how the box is sized on the
  1,280-pixel clip moves it far. Both runs agree at 32: 0.1% there, 0.3% here.
- In the gate form a real flash loses area as the region grows. The hologram falls from 41.1%
  to 25.7% at 128.

The acceptance tests of [issue 67](https://github.com/martinfrancois/seizurecheck/issues/67) pin
lights of 4 and 8 pixels as failures (`crates/seizurecheck-core/tests/flash/motion_acceptance.rs`).
As arithmetic only: seen from three picture heights, a 1080-line frame spans about 19 degrees, so
a checkerboard with a period of 8 pixels has about 7 cycles per degree. This page does not settle
whether lights that small are a hazard.

## Reading B: the region added to the pixel

For a flashing patch that moves, no pixel sees enough flashes
([what a pass does not cover](../what-a-pass-does-not-cover.md)). Reading B keeps today's count
and adds a second one on the mean of a region `W` columns wide around each pixel. A pixel whose
region mean is over the limit joins the flash area. Nothing leaves the area, so no failure of
today turns into a pass.

The scenes are 1,000 by 4 at 30 frames a second, as in
`crates/seizurecheck-core/tests/flash/moving_flashes.rs`. The patch is 300 columns wide, white for
two frames and black for two, and moves 30 columns a frame.

Predicted beforehand: a `W` of about 75 to 210 fails the moving patch and passes two lights 500
columns apart, and every such `W` fails two areas side by side lit in turn. Measured: the patch
fails only from 150, the two lights pass up to 300, and two areas side by side stay under a
quarter. It takes three or four areas.

| Scene | today | 100 | 125 | 150 | 175 | 200 | 250 | 300 |
|---|---|---|---|---|---|---|---|---|
| The patch, moving | 0.0 | 15.3 | 21.0 | **27.3** | **33.0** | **37.1** | **41.1** | **45.1** |
| The patch, standing still | **30.0** | **34.1** | **35.0** | **36.1** | **37.0** | **38.1** | **40.1** | **42.1** |
| The patch, lit steadily, moving | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 |
| Two lights 500 columns apart, pulsing in turn | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.1 | 4.1 |
| Two areas of 300 columns side by side, lit in turn | 0.0 | 8.1 | 10.0 | 12.1 | 14.0 | 16.1 | 20.1 | 24.1 |
| Three areas of 300 columns, lit in turn | 0.0 | 16.2 | 20.0 | 24.2 | **28.0** | **32.2** | **40.2** | **48.2** |
| Four areas of 250 columns, lit in turn | 0.0 | 24.3 | **30.0** | **36.3** | **42.0** | **48.3** | **60.3** | **72.7** |
| Four areas of 125 columns, lit in turn | 0.0 | 24.3 | **30.0** | **36.4** | **39.4** | **41.7** | **46.2** | **49.6** |

An area lit in turn is white for two frames, then all areas are black for two, then the next area
is white. With four areas each pixel has under two flashes a second and the screen has 7.5.

- No width fails the moving patch and passes four areas lit in turn. The moving patch needs 150,
  and four areas fail from 125.
- A flashing patch that moves 30 columns a frame is, frame for frame, a row of overlapping areas
  lit in turn. A region that adds up the first adds up the second.
- seizurecheck passes areas lit in turn under ITU-R, Ofcom and ISO (provisional) because no pixel
  exceeds the count. WCAG has a bound of its own for such areas
  ([ADR 0282](../adr/0282-bound-wcag-area-for-sequential-bursts.md)). ADR 0045 chose that
  reading over a count for the whole frame on Trace's interference sets, and
  `area::transitions_of_different_pixels_do_not_add_up_to_a_count` pins it. Reading B is the
  frame-wide count again at a smaller size.
- The region count grows a flash that stands still, from 30.0% to 36.1% at 150. A flash of
  24.81% of the frame at full contrast would fail.
- No rule text gives a region width. ITU-R BT.1702-3, the Ofcom guidance and WCAG 2.3.1 give an
  area of the screen or of a window, and no size below it over which light is summed.

The region part alone was also run on the 24 harmless clips, read at a width of 640, with regions
of 10% to 30% of the width. 22 of the 23 clips that ran have no pixel over the limit,
`car-park-portrait-25fps.mpg` has 0.85% at 10%, and `simple-animated-clock.webp` did not run. The
flashing `Lightningblackout1.webm` has 74% to 76%. So reading B would add no false alarm on this
footage. It fails on the generated scenes above.

## What was not run

- Either reading inside seizurecheck, on its test suites or on Trace's sets. Both failed a generated
  scene first, which the method asks for before an engine build.
- Ofcom, ISO, WCAG, the Trace proposal and NHK/JBA. The copy holds the ITU-R count only.
- Reading A on the seven other harmless clips that fail a rule set today, and on the flashing
  files apart from the eight seconds with the hologram.
- Reading B with regions of two dimensions. The scenes are four rows high.

## What a fifth attempt starts from

- Summing light over a region has no size that parts scrolling text from small lights lit in
  turn. This is pair 1 of [the third attempt](motion-third-attempt.md#the-pairs-of-pictures)
  again: lights in `N` groups lit in turn give the frames of a periodic picture that moves by
  one `N`-th of its period. A region that averages one away averages the other away.
- So a reading that passes the credits from the frames alone has to use that their text does not
  repeat, or has to follow the motion. The second and third attempts followed it, and the first
  is the gate form of this page with another statistic. Nothing has
  measured whether "does not repeat" can be said without passing noise, which does not repeat
  either.
- The gate form at `S` = 12 fails every scene here except lights of 4 pixels. A text or a
  measurement that says such lights are no hazard at the viewing distance of a rule set would
  reopen it. None is known.
- For a flash that moves, a fixed region cannot stand in for following the object. What ITU-R
  BT.1702-3 Annex 3 lists is motion compensation.
- What would change the picture is still what ADR 0178 named: a text that says which side pair 1
  is on, or measured verdicts of Harding FPA on the acceptance tests and the harmless clips.
