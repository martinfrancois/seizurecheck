# Motion, second attempt: a shift test with a return test

Measured on 2026-11-14 for [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37), after
the first candidate of the [motion prototype](motion-prototype.md), called the first page below, was
not adopted ([ADR 0140](../adr/0140-motion-stays-in-the-flash-count.md)). This page holds a second
reading, every number it was measured with, the values that lost and the generated scenes a later
reading has to keep failing. The reading was not adopted either: [ADR
0156](../adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md). It keeps every flash
failing that was measured, and it changes too little for what it adds.

"Today" on this page is seizurecheck as it is, and "the reading" is the second candidate with the
values it ended on. The words and the footage are those of the first page: the 24 harmless clips
and the five flashing files of [the real-footage page](../reference-set/real-footage.md), areas
as the largest flash area of luminance flashes, as a share of the frame for ITU-R, Ofcom and ISO
(provisional) and of the densest window for WCAG. Under the Trace proposal any admitted area
fails. Bold marks a failure. Flashing footage was judged on numbers and still frames, never on
playback.

How it was run. The reading lived in two throwaway builds, and neither is in the repository.

- A build of `seizurecheck` on top of `56331e0` (the build of the first page) with the reading
  behind an environment variable that carries its numbers. Every number on real footage and on
  the generated scenes comes from it.
- The same change on top of `e7929cb`, to run the test suites of `main` with the reading
  switched on.

So every figure on this page was measured on a build that no longer exists, and none of them can
be run again. The first five scenes under
[the scenes a later reading has to keep failing](#the-scenes-a-later-reading-has-to-keep-failing)
are tests, which hold their verdicts today. The verdicts seizurecheck gives the same footage
today are pinned in [real-footage-results.toml](../reference-set/real-footage-results.toml), and
`cargo xtask real-footage` checks them.

## Results in short

- The reading keeps what flashes failing. Every generated scene of lights, noise, reversals,
  shakes and flashes gets the verdicts it gets today, the two acceptance cases of ADR 0140
  among them, and no result on Trace's test media moves. Two pans and a text crawl are the
  generated scenes whose verdicts change.
- It needs four conditions to do so. A shift test alone passes lights that are lit in turn while
  their squares are small, lights in three groups, textures that jump to the side and back, and
  reversing checkerboards. Only a test whether an earlier picture comes back fails them again.
- A flash on moving content needs motion in its count to fail today, so the reading has to leave
  everything as it is near a flash. That hold is what keeps most false alarms too.
- On the 23 harmless clips with a verdict it changes one clip under ITU-R, Ofcom, ISO and
  NHK/JBA (the credits crawl passes) and two under WCAG (the crawl and the sea waves). The street
  pan, four more WCAG failures and all four failures under the Trace proposal stay.
- It costs 12% to 42% of the time on three clips at 1920 x 1080 and three times the time on a
  fourth, about 600 MB of memory at that size, and one second of state.

## What a pair of frames cannot tell, and what a second of frames can

ADR 0140 ends on one direction that was not tried: inside a box that balances, test whether a
shift of bounded size explains the change. A pan does. New noise does not, because no shift
turns one frame of noise into the next. Lights lit in turn do: with squares of side `s` in two
groups, a shift by `s` down and to the right turns each picture into the next. The same holds
for a checkerboard that reverses, and for any pattern that swaps places with a copy of itself.
One pair of frames is the same for these and for a pan.

More frames tell them apart in one way. Lights lit in turn, a reversing pattern and a texture
that shakes show a picture again that was there a moment ago, at the place where it was or
close to it. A pan across a picture that does not repeat never does: after `n` frames the
picture is `n` shifts away. So the reading asks two things of a box whose rising and falling
transitions balance: does a shift explain the change, and has the picture of the box been there
before, no further than one shift away?

The texts and the science of the first page support the direction and none of the numbers.
ITU-R BT.1702-3 Annex 3 names motion compensation and gives no method. The pattern rules of
ITU-R and Ofcom exempt patterns that flow smoothly in one direction, and Binnie, Findlay and
Wilkins (1985, [PubMed 2408857](https://pubmed.ncbi.nlm.nih.gov/2408857)) found gratings that
oscillate the most and gratings that drift the least epileptogenic. A picture that comes back is
an oscillation, and a picture that never comes back is a drift.

## The reading, exactly

Per frame and per detection stage of luminance transitions, after detection and before the rule
set's own admission. Red transitions are left as they are. With `k` the scale of the frame of [ADR
0049](../adr/0049-flash-area-windows-scale-with-the-frame.md), the frame is cut into boxes of `b =
max(1, floor(128 * k))` pixels from the top left corner, where the first candidate took a box at
every position. The boxes at the right and lower edge are smaller. The search radius is `r = max(1,
floor(16 * k))` pixels. In a box, `up` and `down` are the pixels with a rising and a falling
transition, `n = up + down`, and `pixels` is the size of the box.

A box keeps all its transitions unless every one of these four conditions holds.

1. No net change nearby. A box has a net change at a frame when `8 * |up - down| >= pixels`.
   The condition fails when the box or one of its eight neighbours has a net change at this
   frame or had one within the last second.
2. Balanced and not dense: `4 * |up - down| <= n` and `4 * n < 3 * pixels`. These are the
   balance limit of 1/4 and the dense share of 3/4 of the first candidate, on boxes.
3. A shift explains the change. A shift is a whole part `(dx, dy)` with `-r <= dx, dy < r` plus a
   part of a pixel `(fx / 4, fy / 4)` with `fx` and `fy` from 0 to 3, and never zero in all. So the
   search reaches `r` pixels to one side and a quarter of a pixel less to the other. The shift
   explains a pixel when the luminance of the frame before, taken `dx + fx / 4` to the left and
   `dy + fy / 4` above and interpolated between the four pixels around that place (weights in
   sixteenths, rounded down), stays below the critical difference of the detection stage from the
   new luminance, by the test that makes a transition. For a shift with a part of a pixel it also
   explains the pixel when the new luminance lies between the smallest and the largest of those four
   pixels, or within the critical difference of them, and differs from the interpolated value by at
   most a quarter of their range. The search takes at most 256 of the box's transitions, evenly
   spaced in row order. It tries the whole part `(0, 0)` first and then the others by
   `dx * dx + dy * dy`, then by `dy`, then by `dx`, and for each whole part the parts of a pixel
   by `fy`, then by `fx`. It skips a whole part when, for more than 1/8 of the sample, the new
   luminance lies outside the range of the four pixels of the frame before in the columns `x - dx -
   1` and `x - dx` and the rows `y - dy - 1` and `y - dy` by the critical difference or more, and
   takes the first shift that explains all but 1/8 of the sample. That shift then has to explain all
   but 1/8 of all transitions of the box.
4. The picture does not come back. The length of a shift is the larger of `|dx + fx / 4|` and `|dy +
   fy / 4|`, rounded up to whole pixels, `l`. For every frame at most one second older than the
   newest one, other than the frame before, and every whole displacement `(ex, ey)` with `-l <= ex,
   ey < l`: the picture comes back when, for all but 1/4 of the sample of condition 3, explained or
   not, the new luminance lies within the range of the four pixels of that earlier frame in the
   columns `x - ex - 1` and `x - ex` and the rows `y - ey - 1` and `y - ey`, or within the critical
   difference of it. The four pixels reach one shift away in every direction. A picture that stood
   still before it moved comes back by this rule, one shift away in the frame before the frame
   before. So the reading drops only motion that goes on frame after frame, at more than half a
   pixel a frame.

When all four hold, the transitions the shift explains are dropped before runs are built. The
transitions it does not explain stay.

The chosen values are eleven: the box of 128, the radius of 16, the balance limit 1/4, the dense
share 3/4, the explained share 7/8, the returned share 3/4, the net change of 1/8, one second for
both the hold and the history, the step of a quarter of a pixel, the quarter of the range, and the
sample of 256. The box, the balance limit and the dense share come from the first candidate.

The text states the return test as the prototype ran it, on the sample. A build for use would
have to run it on every transition. Where the prototype is looser than the text: it counted the
second of the hold in frames that have a transition, and it kept at most 24 earlier frames.
Scene changes under NHK/JBA read the transitions after the reading.

## Why each condition is there

Excerpts as on the first page; the stroboscope excerpt holds the two LED flashes of the first
seconds. Three numbers are ITU-R, Ofcom and WCAG, two are ITU-R and Ofcom. The spans of the LED
flashes are WCAG's, with the share of the window.

| Variant | Credits crawl | Hologram excerpt | LED flashes | Street pan clip |
| --- | --- | --- | --- | --- |
| Today | **34.8**, **37.8**, **47.8** | **34.3**, **36.9** | 0.90 to 1.57 s (**31.2**), 1.93 to 3.43 s (**57.5**) | **26.6**, **31.9**, **81.0** |
| Shift in whole pixels and return test over 1/3 s, nothing else | **34.4**, **37.1**, **47.8** | 24.6, **26.9** | 1.00 to 1.37 s (**27.8**), 2.73 to 3.13 s (**30.0**) | 21.3, **26.3**, **77.2** |
| Balance test on boxes alone | 0.0, 0.0, 0.0 | 23.3, **25.4** | none, passes | 0.3, 0.3, 2.1 |
| Balance test with a hold of 1/4, own box | 0.0, 0.0, 0.0 | **32.7**, **35.4** | 3.00 to 3.17 s (**29.7**) | 2.8, 3.8, **26.3** |
| with a hold of 1/8 | 0.0, 0.3, 0.0 | **33.3**, **35.9** | 2.87 to 3.33 s (**39.2**) | 16.4, 22.0, **68.5** |
| with a hold of 1/16 | 1.9, 2.0, 7.5 | **33.8**, **36.4** | 2.33 to 3.40 s (**52.4**) | **25.1**, **30.8**, **80.1** |
| All four conditions, quarter pixels, history 1/3 s, hold 1/16, own box | 4.3, 4.6, 11.6 | **33.9**, **36.6** | 1.00 to 1.43 s (**30.2**), 2.33 to 3.40 s (**53.3**) | **26.4**, **31.8**, **80.3** |
| hold 1/16 with the eight neighbours | 10.4, 11.2, **32.5** | **34.3**, **37.0** | 0.90 to 1.57 s (**31.0**), 1.93 to 3.43 s (**57.6**) | **26.6**, **31.9**, **80.8** |
| hold 1/8 with neighbours | 4.1, 6.4, 11.6 | **34.3**, **37.0** | 0.97 to 1.57 s (**31.2**), 1.93 to 3.40 s (**53.7**) | **26.5**, **31.9**, **80.2** |
| hold 1/16 with neighbours, returned share 7/8 | 9.3, 9.9, **32.5** | **34.3**, **37.0** | 0.93 to 1.57 s (**31.1**), 1.93 to 3.43 s (**57.6**) | **26.6**, **31.9**, **80.8** |
| hold 1/16 with neighbours, explained share 3/4 | 10.7, 11.5, **32.5** | **34.3**, **37.0** | 0.93 to 1.57 s (**31.0**), 1.93 to 3.43 s (**57.6**) | **26.6**, **31.9**, **80.7** |
| hold 1/16 with neighbours, radius 8 | 10.4, 11.2, **32.5** | **34.3**, **37.0** | 0.90 to 1.57 s (**31.0**), 1.93 to 3.43 s (**57.5**) | **26.6**, **31.9**, **81.0** |
| hold 1/16 with neighbours, history 1 s | 12.8, 14.5, **34.1** | **34.3**, **37.0** | 0.90 to 1.57 s (**31.0**), 1.93 to 3.43 s (**57.6**) | **26.6**, **31.9**, **80.9** |
| Tighter match, hold 1/8 with neighbours, history 1/3 s | 4.2, 6.4, 11.6 | **34.3**, **37.0** | 0.93 to 1.57 s (**31.3**), 1.93 to 3.40 s (**54.5**) | **26.6**, **31.9**, **80.2** |
| The reading: the same with a history of 1 s | 7.9, 10.9, 20.2 | **34.2**, **37.0** | 0.93 to 1.57 s (**31.3**), 1.93 to 3.40 s (**54.3**) | **26.6**, **31.9**, **80.2** |

What the rows show.

- Whole pixels are not enough for real footage. The crawl moves by a part of a pixel a frame,
  and a match in whole pixels explains almost none of its thin strokes: 34.4% against 34.8%.
- Without a hold the hologram passes ITU-R with 24.6%. The hologram flashes on a moving
  picture, and per pixel a flash on moving content is undercounted: its count reaches the limit
  only together with the transitions of the motion around it. The first page found the same
  for the first candidate. Any reading that takes motion away near a flash loses that flash,
  so the hold leaves a box and its neighbours as they are for a second after a net change.
- The balance test on boxes, without a shift test, removes nearly all motion and the first
  LED flash with it, with every hold measured. It was not run on the generated scenes; by its
  rule it passes lights lit in turn as the first candidate did.
- The hold decides how much motion stays. With 1/16 and the neighbours the crawl still fails
  WCAG with 32.5%. With 1/8 it passes with 11.6%, and the LED flash at 0.9 s keeps 31.2% of the
  window, 6.2 points over the limit. With the own box alone that flash keeps 30.2% and loses a
  third of its span. The two values rest on these two clips. No text gives either.
- The returned share, the explained share and the radius change the crawl by less than 2 points
  and no flash.
- A history of 1/3 s gives the crawl more room than 1 s: 4.2%, 6.4% and 11.6% against 7.9%, 10.9%
  and 20.2%. No generated scene separates the two: each has the same verdicts with both. One second
  was taken because the flash count looks one second back, so a picture that comes back within that
  second gives its pixels opposing changes inside one count. Lights in eleven or more groups with a
  change at every frame would come back after more than 1/3 s. That scene was not generated.
- The tighter match of the last two rows closes two gaps of the rows above. A new value that
  lies outside the range of the four pixels no longer counts as explained by a part of a pixel,
  which a drop in contrast on a drifting texture did. And the shift found on the sample has to
  hold on every transition of the box.

## Generated scenes

75 frames of 960 x 540 at 30 frames per second (90 frames for the lights with a pause), written
without loss and run through the build. At this size the box has 64 pixels and the radius 8.
"v" is the speed in pixels a frame. "Shift alone" is the shift test in whole pixels without the
other three conditions, with whole parts from `-r` to `r`. It ran on the generated scenes only.
Sizes at 1920 x 1080 are twice the ones named.

| Scene | ITU-R, Ofcom, ISO today | shift alone | reading | WCAG today | shift alone | reading | Trace today | shift alone | reading |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Lights in two groups, squares of 2 pixels | **50.0** | 0.3 | **50.0** | **50.0** | 1.4 | **50.0** | **fail** | pass | **fail** |
| Lights in two groups, squares of 3 pixels | **50.0** | 0.4 | **50.0** | **50.0** | 1.9 | **50.0** | **fail** | pass | **fail** |
| Lights in two groups, squares of 4 pixels | **50.0** | 0.0 | **50.0** | **50.0** | 0.1 | **50.0** | **fail** | pass | **fail** |
| Lights in two groups, squares of 4 pixels, drifting 1 pixel a change | **62.5** | 0.5 | **62.5** | **62.5** | 2.5 | **62.5** | pass | pass | pass |
| Lights in two groups, squares of 4 pixels, drifting 2 pixels a change | **75.0** | 0.4 | **75.0** | **75.0** | 2.0 | **75.0** | pass | pass | pass |
| Lights in two groups, squares of 4 pixels, a change every 4 frames | **50.0** | 0.0 | **50.0** | **50.0** | 0.1 | **50.0** | **fail** | pass | **fail** |
| Lights in two groups, squares of 4 pixels, with a pause of 0.4 s | **50.0** | not run | **50.0** | **50.0** | not run | **50.0** | **fail** | not run | **fail** |
| Lights in two groups, squares of 6 pixels | **50.0** | 0.0 | **50.0** | **50.0** | 0.0 | **50.0** | **fail** | pass | **fail** |
| Lights in two groups, squares of 8 pixels | **50.0** | 0.7 | **50.0** | **50.0** | 0.8 | **50.0** | **fail** | pass | **fail** |
| Lights in two groups, squares of 8 pixels, drifting 1 pixel a change | **56.2** | 1.0 | **56.2** | **56.2** | 3.1 | **56.2** | pass | pass | pass |
| Lights in two groups, squares of 8 pixels, drifting 3 pixels a change | **56.2** | 0.8 | **56.2** | **56.2** | 5.2 | **56.2** | pass | pass | pass |
| Lights in two groups, squares of 8 pixels, a change every 4 frames | **50.0** | 0.7 | **50.0** | **50.0** | 0.8 | **50.0** | **fail** | pass | **fail** |
| Lights in two groups, squares of 8 pixels, with a pause of 0.4 s | **50.0** | not run | **50.0** | **50.0** | not run | **50.0** | **fail** | not run | **fail** |
| Lights in two groups, squares of 16 pixels | **50.0** | **50.0** | **50.0** | **50.0** | **50.0** | **50.0** | **fail** | **fail** | **fail** |
| Lights in two groups, squares of 16 pixels, drifting 1 pixel a change | **53.7** | **53.7** | **53.7** | **53.8** | **53.8** | **53.8** | **fail** | **fail** | **fail** |
| Lights in two groups, squares of 16 pixels, a change every 4 frames | **50.0** | **50.0** | **50.0** | **50.0** | **50.0** | **50.0** | **fail** | **fail** | **fail** |
| Lights in two groups, squares of 32 pixels | **50.0** | **50.0** | **50.0** | **50.0** | **50.0** | **50.0** | **fail** | **fail** | **fail** |
| Lights in three groups, squares of 4 pixels, a change every frame | **33.3** | 0.4 | **33.3** | **33.3** | 1.4 | **33.3** | pass | pass | pass |
| Lights in three groups, squares of 4 pixels, a change every 2 frames | **33.3** | 0.4 | **33.3** | **33.3** | 1.4 | **33.3** | pass | pass | pass |
| Lights in three groups, squares of 6 pixels, a change every frame, drifting 1 pixel a change | **43.8** | not run | **43.8** | **44.0** | not run | **44.0** | pass | not run | pass |
| Lights in three groups, squares of 6 pixels, a change every 2 frames, drifting 1 pixel a change | 22.2 | not run | 22.2 | 22.5 | not run | 22.5 | pass | not run | pass |
| Lights in three groups, squares of 8 pixels, a change every frame | **33.3** | 2.9 | **33.3** | **33.4** | 10.8 | **33.4** | pass | pass | pass |
| Lights in three groups, squares of 8 pixels, a change every 2 frames | **33.3** | 2.9 | **33.3** | **33.4** | 10.8 | **33.4** | pass | pass | pass |
| Lights in three groups, squares of 16 pixels, a change every frame | **33.3** | **33.3** | **33.3** | **34.0** | **34.0** | **34.0** | pass | pass | pass |
| Lights in three groups, squares of 16 pixels, a change every 2 frames | **33.3** | **33.3** | **33.3** | **34.0** | **34.0** | **34.0** | pass | pass | pass |
| New noise in blocks of 1 pixel | **99.9** | **99.9** | **99.9** | **54.5** | **54.5** | **54.5** | **fail** | **fail** | **fail** |
| New noise in blocks of 2 pixels | **99.9** | **99.9** | **99.9** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| New noise in blocks of 4 pixels | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| New noise in blocks of 8 pixels | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| New noise in blocks of 16 pixels | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| New noise in blocks of 32 pixels | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Rows of blocks of 4 pixels: every other row new noise, the rest a pan at v2 | **84.5** | **84.5** | **84.5** | **92.3** | **92.3** | **92.3** | pass | pass | pass |
| Rows of blocks of 8 pixels: every other row new noise, the rest a pan at v4 | **86.0** | **84.3** | **86.0** | **97.3** | **97.3** | **97.3** | pass | pass | pass |
| Checkerboard of 2 pixels that reverses | **100.0** | 0.4 | **100.0** | **100.0** | 1.6 | **100.0** | **fail** | pass | **fail** |
| Checkerboard of 8 pixels that reverses | **100.0** | 12.5 | **100.0** | **100.0** | 12.6 | **100.0** | **fail** | pass | **fail** |
| Checkerboard of 32 pixels that reverses | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Stripes of 32 pixels that switch off every two frames, drifting at v4 | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Stripes of 32 pixels that reverse every two frames, still | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Stripes of 32 pixels that reverse every two frames, drifting at v4 | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Shake over blocks of 8 pixels, 1 pixel | 6.2 | 0.0 | 6.2 | 7.4 | 0.0 | 7.4 | pass | pass | pass |
| Shake over blocks of 8 pixels, 3 pixels | 18.6 | 0.0 | 18.6 | 21.8 | 0.0 | 21.8 | pass | pass | pass |
| Shake over blocks of 8 pixels, 8 pixels | **49.5** | 0.4 | **49.5** | **57.1** | 2.3 | **57.1** | **fail** | pass | **fail** |
| Shake over blocks of 32 pixels, 8 pixels | 12.2 | 0.1 | 12.2 | 22.4 | 0.9 | 22.4 | pass | pass | pass |
| Blocks of 8 pixels that go 3 pixels forward and 3 back in turn | 18.5 | 0.0 | 18.5 | 21.6 | 0.0 | 21.6 | pass | pass | pass |
| Blocks of 8 pixels that go 4 pixels forward and 2 back in turn | **31.0** | 0.0 | **31.0** | **43.6** | 0.0 | **43.6** | pass | pass | pass |
| Blocks of 8 pixels that go 5 pixels forward and 1 back in turn | 22.9 | 0.0 | 22.9 | **29.8** | 0.3 | **29.8** | pass | pass | pass |
| Texture of 2 pixels at v2 whose contrast drops in every other frame | **100.0** | not run | **100.0** | **100.0** | not run | **100.0** | **fail** | not run | **fail** |
| Texture of 4 pixels at v3 whose contrast drops in every other frame | **100.0** | not run | **100.0** | **100.0** | not run | **100.0** | **fail** | not run | **fail** |
| Flash of the whole background behind a foreground of blocks of 8 pixels that moves at v4 | **80.5** | **47.3** | **80.5** | **89.4** | **67.5** | **89.4** | **fail** | **fail** | **fail** |
| Flash of the whole background behind a foreground of blocks of 32 pixels that moves at v4 | **69.1** | **66.3** | **69.1** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Flashing square of 300 pixels that moves at v16 | 22.0 | 21.5 | 22.0 | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Text crawl, v2, with a flash of the whole frame | **99.9** | **98.9** | **99.9** | **100.0** | **99.9** | **100.0** | **fail** | **fail** | **fail** |
| Pan across blocks of 32 pixels, v8, with a flash of the whole frame | **76.3** | **69.6** | **76.3** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Pan across blocks of 8 pixels, v4, with a flash of the whole frame | **95.0** | **62.2** | **95.0** | **99.9** | **79.6** | **99.9** | **fail** | **fail** | **fail** |
| Pan across blocks of 8 pixels, v1 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | pass |
| Pan across blocks of 8 pixels, v2 | 2.1 | 0.0 | 0.8 | 7.2 | 0.2 | 3.7 | pass | pass | pass |
| Pan across blocks of 8 pixels, v4 | **68.2** | 0.3 | 19.6 | **85.6** | 2.8 | **50.3** | pass | pass | pass |
| Pan across blocks of 8 pixels, v8 | **100.0** | 13.7 | **74.6** | **100.0** | 24.2 | **95.4** | **fail** | pass | pass |
| Pan across blocks of 8 pixels, v16 | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Pan across blocks of 32 pixels, v8 | 2.6 | 0.4 | 2.6 | **29.7** | 4.3 | **29.7** | pass | pass | pass |
| Pan across blocks of 32 pixels, v16 | **69.5** | **69.5** | **69.5** | **100.0** | **100.0** | **100.0** | pass | pass | pass |
| Pan across blocks of 128 pixels, v32 | 1.6 | 1.6 | 1.6 | **37.6** | **37.6** | **37.6** | pass | pass | pass |
| Stripes of 8 pixels a period, v2 | **100.0** | 0.2 | **100.0** | **100.0** | 1.2 | **100.0** | **fail** | pass | **fail** |
| Stripes of 32 pixels a period, v8 | **100.0** | 15.4 | **100.0** | **100.0** | **28.8** | **100.0** | **fail** | pass | **fail** |
| Stripes of 32 pixels a period, v16 | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **fail** | **fail** | **fail** |
| Stripes of 128 pixels a period, v16 | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | **100.0** | pass | pass | pass |
| Text crawl, v2 | 0.0 | 0.0 | 0.0 | 0.1 | 0.0 | 0.0 | pass | pass | pass |
| Text crawl, v4 | 15.9 | 0.2 | 6.6 | **27.3** | 1.2 | 21.5 | pass | pass | pass |
| Disc that crosses, v8 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | pass | pass | pass |

Read by class:

- Lights lit in turn. The shift test alone passes them with squares of 2 to 8 pixels in two
  groups, at every rate, drifting, and in three groups. The reading fails every one as today.
  Squares of 16 pixels and more are outside the radius and fail under both.
- Noise. No shift explains new noise at any block size. One number moves: blocks of 8 pixels
  have 98.8% under the Trace proposal against 98.9%, because a few boxes match by chance.
- Reversals, shakes and jerky textures. The shift test alone passes a reversing checkerboard of
  2 and 8 pixels, and takes the area of every shake and of every texture that goes forward and
  back down to under 1%. The reading leaves all of them as today: the picture of two frames
  earlier is back in place.
- Bursts. Lights with a pause of 0.4 s fail as today with both histories. One more scene ran
  through the tests of the second build only: squares of 8 pixels at 1920 x 1080 that stand
  still for a second and then change 7 or 8 times, 3 frames apart. All six rule sets fail it
  today and with the reading.
- A flash of the background behind a moving foreground, and a pan with a flash of the whole
  frame. The shift
  test alone takes up to 33 points off the area. The reading leaves them as today, by the hold.
- A drop in contrast on a drifting texture fails with 100% as today.
- Pans and crawls, the content the reading is for. A text crawl at 4 pixels a frame passes WCAG
  with 21.5% (27.3% today). A pan across blocks of 8 pixels at 4 pixels a frame passes the
  broadcast rule sets with 19.6% (68.2% today) and still fails WCAG with 50.3%. At 8 pixels a
  frame it still fails with 74.6%. A pan across blocks of 32 pixels and every pan across stripes
  are as today: stripes repeat, so their picture comes back.

### The scenes a later reading has to keep failing

Each of these fails today, and each satisfies some condition under which a test for motion
drops transitions. The first five are tests in
`crates/seizurecheck-core/tests/flash/motion_acceptance.rs`, on frames of 480 x 270, where the
squares named here have a quarter of the side. With the shift test alone switched on in the
throwaway build all five tests fail, each at its first case, where all six rule sets pass the
scene. The second case of tests 2 and 4 has squares wider than the radius, which that shift
test does not explain. With the reading the five tests pass.

1. Lights in two groups lit in turn with squares of 4 and 8 pixels at 1920 x 1080. ADR 0140 has
   16, 32 and 64 pixels. A shift inside the radius explains the small ones.
2. Lights in three groups lit in turn, a change every two frames, squares of 16 and 32 pixels.
   No picture is the one of two changes earlier. The Trace proposal passes them today, because
   a ninth of a window rises at a change.
3. Lights in two groups with squares of 16 pixels and a pause of 0.4 s in every 0.9 s, for a
   test that looks back a fixed time for the picture to come back.
4. Lights in two groups with squares of 16 and 32 pixels that drift 4 pixels up and to the left
   at every change. No earlier picture comes back exactly. The Trace proposal passes the smaller
   squares today.
5. Random blocks of 16 pixels that jump 16 pixels to the side and back at every frame.
6. A reversing checkerboard of 4 and 16 pixels.
7. A background that flashes every two frames behind a foreground of random blocks of 16 and
   64 pixels, which moves 8 pixels a frame and hides half of it. The background has code value
   60 when it is dark, so the foreground stays visible.
8. Rows of blocks of 8 and 16 pixels where every other row is new noise and the rest pans.
9. Random blocks of 16 pixels that go 8 pixels forward and 4 back in turn.
10. A texture of 4 and 8 pixels that drifts while its contrast drops in every other frame.
11. A flash of the whole frame over a pan and over a text crawl.

## Real footage

### The harmless clips

Whole files, largest area. The clips that the reading does not change are in the first page's
table under "today".

| Clip | ITU-R today | reading | Ofcom, ISO today | reading | WCAG today | reading | Trace today | reading |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `tears-of-steel-credits-crawl.mov` | **34.8** | 7.9 | **37.8** | 10.9 | **47.8** | 20.2 | pass | pass |
| `sea-waves-pier.webm` | 4.7 | 1.2 | 4.7 | 1.4 | **32.7** | 11.3 | pass | pass |
| `lucy-spacecraft-portrait.mp4` | 4.0 | 1.2 | 5.3 | 2.1 | 1.1 | 0.2 | pass | pass |
| `cosmos-laundromat-4k-10bit.mp4` | 1.1 | 0.1 | 1.3 | 0.2 | 6.8 | 1.5 | pass | pass |
| `big-buck-bunny-meadow-1080p60.mp4` | 5.5 | 4.7 | 5.6 | 4.7 | **43.4** | **43.3** | **fail** | **fail** |
| `tears-of-steel-bridge-daylight.mov` | 0.8 | 0.6 | 0.8 | 0.7 | 7.5 | 6.5 | pass | pass |
| `big-buck-bunny-forest-2160p60.mp4` | 2.3 | 2.2 | 2.7 | 2.7 | 11.3 | 11.3 | **fail** | **fail** |
| `tears-of-steel-street-pan.mov` | **26.6** | **26.6** | **31.9** | **31.9** | **81.0** | **80.2** | **fail** | **fail** |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | 2.9 | 2.9 | 3.2 | 3.2 | **29.3** | **29.4** | **fail** | **fail** |
| `car-park-portrait-25fps.mpg` | 17.0 | 17.0 | 18.5 | 18.5 | **65.4** | **65.4** | pass | pass |
| `tears-of-steel-dark-interior.mov` | 4.2 | 4.2 | 5.5 | 5.5 | **43.7** | **43.7** | pass | pass |

| Rule set | Clips that fail today, of 23 with a verdict | With the reading |
| --- | --- | --- |
| ITU-R, Ofcom, ISO (provisional) | 2 | 1 |
| NHK/JBA, on the 21 clips below 2160p | 2 | 1 |
| WCAG | 7 | 5 |
| Trace proposal | 4 | 4 |

No clip fails that passes today. The fade to black rises by 0.1 points under WCAG: when a
transition is dropped, the run it belonged to starts or ends at another frame, and one more
pixel can exceed the limit in the second that decides.

Why the rest stays, from the counters of the build for one detection stage. A box comes up
for the test when it has transitions, balances and is not dense.

| Clip | Boxes that come up | kept by the hold | a shift explains | of those, the picture came back |
| --- | --- | --- | --- | --- |
| Credits crawl | 17 444 | 124 | 14 998 | 6 975 |
| Sea waves | 18 466 | 204 | 7 303 | 4 437 |
| Street pan clip | 19 547 | 5 435 | 5 944 | 3 441 |
| Meadow | 20 115 | 11 757 | 4 567 | 4 037 |
| Dark interior | 7 347 | 3 601 | 1 669 | 859 |
| Car park | 5 046 | 4 421 | 220 | 136 |
| Fade to black | 9 163 | 7 744 | 267 | 161 |
| Forest | 14 631 | 5 490 | 4 817 | 4 501 |

- The hold. In the car park, the fade to black and the meadow the hold keeps 58% to 88% of the
  boxes: a cut, a fade, a person who walks through, anything that changes the luminance of a
  box one way, keeps the motion around it for a second.
- No shift explains it. In the street pan clip a shift explains 42% of the boxes the hold
  leaves. The rest holds several motions at once, blur that changes with the speed, or things
  that turn and change shape.
- The picture comes back. Of the boxes a shift explains, 47% to 93% show an earlier picture
  again. House fronts with rows of windows, railings, waves and lines of text repeat along the
  direction of the motion, and a branch that swings and a wing that beats come back to where
  they were.

### The credits of the whole film

The credits crawl clip is 8 s of the credits of Tears of Steel. In the whole film the credits run
from 652 to 697 s. Under ITU-R, Ofcom and ISO they stop failing: today they fail from 656.1 to 694.8
s, with up to 38.4% under ITU-R and 41.3% under Ofcom. Under WCAG they fail today from 652.5 to
697.0 s with 56.2% of the window, and with the reading five stretches still fail: 655.6 to 661.3 s
with 41.2%, 670.9 to 677.5 s with 44.4%, 678.3 to 678.4 s with 26.5%, 678.8 to 684.1 s with 37.9%
and two frames at 684.4 s with 25.8%. On an excerpt from 652 to 664 s a shift explains 21 160 boxes,
and for 10 182 of them the picture came back. Lines of text at an even distance are a picture that
comes back, one line after the other.

### The footage that flashes

Whole files, span by span.

| File | Today | With the reading |
| --- | --- | --- |
| `Lightningblackout1.webm` | 1.12 to 1.68 s under every rule set, 72.9% to 100% | identical |
| `Lightningstorm01.webm` | two spans under ITU-R, Ofcom and ISO, three under WCAG, four under Trace | identical |
| Night-vision file, muzzle flashes | WCAG 151.75 to 152.25 s with 66.8%, Trace two spans | identical |
| Stroboscope file, ITU-R, Ofcom, ISO, Trace | one span under ITU-R, three each under Ofcom, ISO and Trace, up to 80.1% | identical |
| Stroboscope file, WCAG, the flashing from 5.2 s on | two spans with 100% | identical |
| Stroboscope file, WCAG, LED flashes | 0.90 to 1.57 s with 31.2%, 1.93 to 3.43 s with 57.5% | 0.93 to 1.57 s with 31.3%, 1.93 to 3.40 s with 54.3% |
| Tears of Steel, hologram at 308 s | 308.50 to 308.96 s, ITU-R 32.7%, Ofcom 35.5% | the same span, 32.6% and 35.5% |
| Tears of Steel, Trace | 25 spans | identical |
| Tears of Steel, ITU-R | 11 spans | the 9 before the credits are identical but for the hologram's 0.1 points |
| Tears of Steel, Ofcom and ISO | 11 spans | 10; 283.50 to 284.00 s with 26.4% becomes 283.71 to 283.83 s with 25.4% |

The smallest margins of a flash with the reading are the LED flash at 0.9 s, 6.3 points over
WCAG's limit, and the hologram, 7.6 points over ITU-R's. Both are above the 2.3 points by which
an excerpt differs from its whole file. The span at 283.5 s that loses a point is the pan across
house fronts of the street pan clip, judged from a contact sheet: motion, and still failing.
Under WCAG four short spans of the film that fail today with 25.4% to 28.8% of the window pass
(at 160.3, 452.2, 571.6 and 713.3 s). They were not judged from frames.

## Trace's test media and seizurecheck's own tests

With the reading switched on in the build on top of `e7929cb`, `cargo test -p seizurecheck-core`
passes for the three test programs that analyse video: `flash` (347 tests, with the two
acceptance tests of ADR 0140, the agreement with Trace's lists of 137 of 138, 48 of 52 and 172
of 176, and both digest tests), `documented_cases` (13) and `pattern` (31). No digest moves, so
no verdict, failure, warning or area on Trace's media or on the generated set changes. In the
acceptance test for lights a shift explains 261 boxes in each detection stage, and the return
test keeps all of them.

## Cost

CPU time of one analysis at 1920 x 1080, the smaller of two runs, on a machine that ran other
work at the same time, and the peak memory of the process.

| Clip | Frames | Today | With the reading | Peak memory today | with the reading |
| --- | --- | --- | --- | --- | --- |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 242 | 25.9 s | 29.1 s | 863 MB | 1454 MB |
| `big-buck-bunny-meadow-1080p60.mp4` | 482 | 69.3 s | 81.8 s | 938 MB | 1527 MB |
| `fence-line-prairie.webm` | 180 | 21.5 s | 30.5 s | 814 MB | 1398 MB |
| `sea-waves-pier.webm` | 179 | 26.5 s | 78.5 s | 811 MB | 1397 MB |

The time grows with the number of boxes that reach the search: 12%, 18% and 42% on three clips
and three times on the sea waves, 6.8 frames a second against 2.3. The memory is the second of
earlier luminance, which the prototype kept as 24 frames of 4 bytes a pixel for each of three
detection stages. A build for use could try each box's last shift first, keep the second at one
byte a pixel and run the boxes on several threads. None of that was built or measured.

## What a third attempt starts from

A third attempt was made afterwards: [motion, third attempt](motion-third-attempt.md). It was
not adopted either
([ADR 0178](../adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md)).

- The acceptance cases are now seven tests, and the list above has six more scenes.
- A test on one pair of frames cannot tell a pan from content that swaps places with a copy of
  itself. A test on a second of frames can, by asking whether a picture comes back, and then it
  also keeps every pan across a picture that repeats: text, windows, railings, waves.
- A flash on moving content is undercounted per pixel, so motion can only go where nothing
  flashes nearby. Counting such a flash in full, by a rule a text supports, would come first.
  The join of the first candidate did that with no text behind it.
- The false alarms that stay fall into four classes: motion beside or soon after a change of
  luminance (the hold), motion that no single shift explains (several motions in a box, blur,
  things that turn), motion across a picture that repeats (the return test), and fast motion of
  things larger than the box (no balance, the first page's class). The last three are also
  what lights lit in turn, new noise and reversals look like to any test that reads rises and
  falls or shifts, and the texts name no property that tells them apart.
- What would change this: a published method, or measured verdicts of Harding FPA, the
  analyser that broadcasters accept ([existing tools](existing-tools.md)), on the acceptance
  cases and on the harmless clips. If that tool passes lights lit in
  turn at some size, step 1 of the
  [four-step procedure](../adr/0015-four-step-procedure-for-interpretations.md) has a source
  for a size, and the cases change. Until then a failure that looks like motion gets a note in
  the report ([issue 72](https://github.com/martinfrancois/seizurecheck/issues/72)).
