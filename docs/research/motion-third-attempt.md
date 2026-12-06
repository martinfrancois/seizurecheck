# Motion, third attempt: one shift for the whole picture

Measured on 2026-11-15 for [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37), after
the [first candidate](motion-prototype.md) and the [second](motion-second-attempt.md) were not
adopted ([ADR 0140](../adr/0140-motion-stays-in-the-flash-count.md),
[ADR 0156](../adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md)). This page holds
a diagnosis of the second reading, a third reading in six forms, every number each form was
measured with, and the pairs of pictures that all three attempts ran into. The third reading was
not adopted either:
[ADR 0178](../adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md). Its strictest
form still passes flashes that seizurecheck's own tests pin, and it gains less than the second
attempt did.

"Today" on this page is seizurecheck as it is. The words and the footage are those of the two earlier
pages: the 24 harmless clips and the five flashing files of
[the real-footage page](../reference-set/real-footage.md), areas as the largest flash area of
luminance flashes, as a share of the frame for ITU-R, Ofcom and ISO (provisional) and of the
densest window for WCAG. Under the Trace proposal any admitted area fails. Bold marks a failure.
Flashing footage was judged on numbers and still frames, never on playback.

How it was run. The reading lived in one throwaway build that is not in the repository: `seizurecheck`
on top of `71964b2` with the reading behind an environment variable that carries the search range
and one bit per test. The flash check of `71964b2` is the flash check of today. The same build ran
the test suites with the switch on.

So every figure on this page was measured on a build that no longer exists, and none of them can be
run again. The five scenes under [the scenes that became tests](#the-scenes-that-became-tests) are
tests, which hold their verdicts today. The verdicts seizurecheck gives the same footage today are
pinned in [real-footage-results.toml](../reference-set/real-footage-results.toml), and
`cargo xtask real-footage` checks them.

## Results in short

- The false alarms that the second reading left are fast motion of the whole picture. One shift
  per frame explains 78% to 94% of the changed pixels of the street pan, the tracking shot and
  the camera move past the panels, at 21 to 67 pixels a frame at 1920 by 1080. The second reading
  searched 16 pixels.
- A reading that drops what one shift of the picture explains passes those clips, the credits
  crawl, the dark interior, the car park and the sea waves under every rule set. It also fails
  all 12 acceptance tests, passes the hologram under the broadcast rule sets and passes the LED
  flash.
- Each kind of flash that the shift explains needed a test of its own, six in the end. Each test
  keeps transitions of real motion too. With four tests the acceptance tests pass, no harmless
  clip fails a broadcast rule set, 4 fail WCAG, and at least 39 pinned flash tests fail. With six
  tests 14 pinned flash tests fail, the credits crawl fails the broadcast rule sets again and 6
  clips fail WCAG.
- The reason is not the search. A flash and a motion can give the same frames, exactly or to
  within what the detector counts as no change. [The pairs](#the-pairs-of-pictures) are listed
  below.
- It costs 6% to 32% of the time on four clips at 1920 by 1080, 49 to 93 MB of memory and one
  second of state.

## Against the bar set beforehand

What a reading had to show was set before anything was measured. Form A is the shift alone, E has
four tests and F all six ([the forms](#the-six-tests-what-each-answers-and-what-each-cost)).

| What a reading had to show | A | E | F |
| --- | --- | --- | --- |
| 1. Every acceptance test passes unchanged, and scenes built to attack the reading fail too | No. 12 of 12 fail | Yes | Yes |
| 2. Every pinned flash and pattern test, the agreement with Trace's lists and the documented cases keep their verdicts | Not run | No. At least 39 tests of `flash` fail | No. 14 of the 417 tests of `flash` fail. The documented cases, the pattern tests and the command's test on Trace's videos pass |
| 3. The five flashing files fail where they fail today, by more than 2.3 points | No. The hologram passes ITU-R and Ofcom, the LED flash passes WCAG | The hologram, the LED flash and the rifle fire fail on their cuts, the LED flash with 49.3% for 57.7%. The run on the files was stopped early | No, for one span: 4 pixels at a lightning flash pass the Trace proposal. The other failures at flashes hold, the smallest 6 points over its limit. The fights of the film lose spans whose cause the real-footage page leaves open |
| 4. No harmless clip fails that passes today. As a guide for a gain clearly larger than the second attempt's: none fails a broadcast rule set and at most three fail WCAG | None of the 6 it ran on fails a broadcast rule set, 1 fails WCAG | 0 and 4. None fails that passes today | 1 and 6, less than the second attempt's 1 and 5. None fails that passes today |
| 5. Cost. As a guide at most 10% more time on footage that passes and 200 MB more at 1920 by 1080 | Not measured | Not measured | 6% and 13% more time on the two clips that pass today, 23% and 32% on the two that fail WCAG. 49 to 93 MB |
| 6. The two shapes of issue 52 pass, if the reading reaches the pattern check | It does not reach it | The same | The same |

Point 2 decides: a reading that fails a pinned flash test passes a flash. Nothing ships without
points 1 to 3.

## Diagnosis

The second reading keeps the transitions of a box of 128 pixels when a net change happened in it
or next to it within a second (the hold), when its rises and falls do not balance, when no shift
of up to 16 pixels explains it, or when the picture came back. A build with counters said which
of these kept the transitions of each false alarm that stayed. The share is of the transitions at
pixels over the flash limit in the seconds that fail. The clips of Tears of Steel are 1280 by 534
at 24 frames a second. The last column is a separate check outside the build: one whole-pixel
shift for the frame, of up to 128 pixels, and the share of the changed pixels it explains.

| Clip | Fails today | Kept by | Of what the hold kept | One shift for the frame explains |
| --- | --- | --- | --- | --- |
| Street pan clip | ITU-R, Ofcom, ISO 32.1%, WCAG 81.3% | the hold, 100%: 90% for a net change in the own box, 10% for one next to it | 40% do not balance, for 56% no shift of the box | 87% to 90%, at 14 to 22 pixels a frame |
| Tracking shot of the film at 272 s | ITU-R, Ofcom, ISO 63.6%, WCAG 97.1% | the hold, 100%, 95% own box | 33% do not balance, for 60% no shift of the box | 89% to 94%, at 14 to 25 pixels a frame |
| Camera move past the panels at 48 s | ITU-R, Ofcom, ISO 30.5%, WCAG 85.0% | the hold, 100% own box | 37% to 45% do not balance, for 43% to 45% no shift of the box | 78% to 90%, at up to 45 pixels a frame |
| Credits crawl and credits of the film | ITU-R, Ofcom, ISO, WCAG | the picture came back, 49% to 60%, by a test looser than the second reading's | | 94% |
| Meadow, 1920 by 1080 at 60 frames a second | WCAG | the hold, 76% to 87% own box | 35% to 43% do not balance, for 24% to 50% no shift of the box | 25% to 39% |
| Fade to black | WCAG | the hold, 100% own box | 48% to 66% do not balance | 0% |
| Dark interior | WCAG | not counted | | 97% to 99.8%, at 23 pixels a frame falling to 1 |
| Car park, 720 by 1280 | WCAG | not counted | | 80% to 86%, at 16 to 28 pixels a frame |
| Sea waves | WCAG | not counted | | 84% to 86%, at 14 pixels a frame |

The same check on two flashes. The three pairs of frames at which the hologram at 308 s changes
change 50% of the frame, and the best shift explains 7% to 15% of that. The LED flashes of the
stroboscope file change 2.6% to 11% of the frame, and the best shift, 2 to 12 pixels long,
explains 40% to 87% of it.

What the table says:

- The broadcast false alarms that stay are fast motion of the whole picture: 14 to 45 pixels a
  frame at 1280 by 534, which is 21 to 67 at 1920 by 1080. The second reading found no shift
  for the box because it searched 16 pixels, and its hold and its balance test fire on large
  things that move fast.
- The meadow and the fade to black are not motion of the picture. In the meadow a wing beats.
  In the fade nothing moves.
- The LED flash is a warning: a shift explains up to 87% of the pixels a real flash changes.
- The two shapes of [issue 52](https://github.com/martinfrancois/seizurecheck/issues/52), a pattern
  that turns and a pan across unequal stripes, fail in the pattern check and not in the flash
  count. No condition of the second reading touches them, and the third reading does not reach
  the pattern check either.

Still frames of the clips support this. The car park clip is a hand-held walk past a fence near
the camera with buildings far away, so no one shift fits it. The hologram is an overlay that goes
bright and dark every second frame over about 45% of the frame, so the area that fails is the
flash itself. The LED of the stroboscope file is small and lights the arm and the table around
it, and the camera hardly moves.

## The reading, exactly

Per frame and per detection stage, after detection. `k` is the larger of `width / 1920` and
`height / 1080`. Lengths scale with `k` and are at least 1.

```text
range  = floor(96k)          # the longest shift, per axis
tile   = floor(128k)         # the side of a tile, the box of ADR 0158
second = the frames inside the counting window of one second

1. The shift of the frame.
   Halve the frame and the frame before until the range is 8 pixels or less. At that size try
   every whole shift and keep the three with the fewest pixels that differ by the critical
   difference, no two of them neighbours. Refine each by 1 pixel per level down to full size,
   on about 20 000 pixels per level. Add the shift found the same way from rest. Of these take
   the one that explains the most of up to 8192 of the frame's transitions, the shortest on a
   tie. Refine it by up to 3 quarters of a pixel per axis the same way.

2. A transition is explained when
   a. the transition test finds no transition at its pixel against the frames of the lookback,
      each moved by the shifts since then (bilinear at a quarter of a pixel), and
   b. what the pixel showed in the frame before is found, to within the critical difference,
      in the new frame at the pixel plus the shift, rounded to whole pixels.
   A pixel whose source lies outside the frame is not explained.

3. An explained transition is dropped, unless one of these keeps it:
   share   in its tile fewer than 7/8 of the transitions with a source inside the frame are
           explained;
   path    for some n up to a second, the shifts of the last n frames sum to less, on both
           axes, than the longest single shift among them;
   line    the frame before repeats at the pixel: for the tile's best step s along the line
           of the shift, longer than the shift and up to a third of what the shift travels
           in a second, the pixel and the pixel s away agree, the pixel's new value agrees
           with the frame before one shift and s away, and one of three places on the way
           differs. The best step is the one with the most of 128 sampled transitions. The
           difference between the shift and the next best candidate is tried as a step too;
   again   a transition of the same direction happened before, at the offset of up to
           floor(4k) pixels and the number of frames ago, at least 2, that are most common
           among 128 sampled transitions of its tile.

A frame whose shifts over the lookback are all zero drops nothing.
```

Six tests are in there: the three that keep a transition by share, path and line, the one named
again, the second half of the line test ("one of three places on the way differs") and step 2b.
The state is the shifts of the last second and, per pixel and direction, the frame of the last
transition.

## The six tests, what each answers and what each cost

Each test but one came from a flash that passed. The one, a repeat only across a change, narrows
the line test. The clips of the table are the ones the forms ran on, largest area under ITU-R /
Ofcom / WCAG.

| Form | What it adds | Street pan clip | Credits crawl clip | Car park | Tracking shot cut | Hologram cut | LED flash cut | Rifle fire cut |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Today | | **26.9** / **32.1** / **81.3** | **34.8** / **37.8** / **47.8** | pass / pass / **65.4** | **60.8** / **63.6** / **97.1** | **35.5** / **38.3** / **86.8** | pass / pass / **57.7** | **72.3** / **76.6** / **100.0** |
| A | The shift alone, steps 1 and 2a | pass | pass | pass | pass | pass / pass / **67.0** | pass | pass / **26.2** / **99.4** |
| B | A and the hold of the second reading on what the shift does not explain | pass / pass / **58.3** | not run | pass / pass / **52.4** | pass / pass / **74.2** | **35.7** / **38.5** / **86.9** | pass / pass / **54.8** | **70.1** / **76.0** / **100.0** |
| C | A and share, path, line, with one candidate shift | pass | **34.8** / **37.8** / **47.8** | pass / pass / **54.2** | pass / pass / **38.0** | **35.6** / **38.4** / **86.9** | pass / pass / **48.2** | **44.2** / **53.6** / **100.0** |
| D | C with four candidate shifts | not run | pass | pass / pass / **54.0** | pass / pass / **38.0** | **35.6** / **38.1** / **86.9** | not run | not run |
| E | D and again | pass / pass / **25.1** | pass | pass / pass / **56.1** | pass / pass / **44.3** | **35.5** / **38.1** / **86.8** | pass / pass / **49.3** | **52.8** / **61.5** / **100.0** |
| F | E, a repeat only across a change, and step 2b | pass / pass / **26.9** | **34.5** / **37.4** / **47.8** | pass / pass / **62.1** | pass / pass / **53.1** | **35.5** / **38.2** / **86.8** | pass / pass / **54.7** | **56.4** / **63.7** / **100.0** |

On these clips form A ran with the transition test against the frame before only. At 24 to 30
frames a second that is the whole lookback. On the generated scenes and in the tests it ran
against the whole lookback, as the other forms do.

- **Share.** With the shift alone the hologram passes the broadcast rule sets and the LED flash
  passes WCAG. In a frame of the flash the shift explains 13% to 20% of the flash's transitions
  by chance, and a pixel with exactly seven transitions in its second passes when it loses one.
  The hold of the second reading on what stays unexplained brings the flashes back (form B) and
  most false alarms with them: background that a moving thing uncovers and picture that enters
  at the edge of the frame are net changes too. The share test asks the tile instead. Its 7/8
  has this reason: where a texture of two levels moves, half the pixels change and the shift
  explains half the transitions of a flash by chance, so a flash that covers a share `a` of a
  tile leaves `a / 2` unexplained among `(1 + a) / 2` transitions, and that is under 1/8 only
  for `a` up to 1/7. It errs to the loose side for a flash on less than a seventh of a tile and
  for textures with more levels. It keeps 9% to 67% of the transitions of the harmless clips
  below.
- **Path.** A texture that jumps to the side and back and lights in two groups are a shift at
  every change. The shifts of two changes sum to nothing. The test keeps every transition of a
  frame at which the picture is back in place by its own shifts. It also fires where a
  hand-held camera swings back: in 36 of the 129 frames of the car park.
- **Line.** Lights in three or more groups never come back in place. The picture repeats along
  the line of the shift instead. The test keeps 16% to 20% of the transitions of the street
  pan, the tracking shot and the dark interior, whose house fronts and walls repeat too. An
  early version sampled every 32nd pixel of a tile. Bars of 16 pixels lined up with that sample
  and passed, so the sample is now scrambled.
- **Four candidates.** With one candidate the credits kept failing: the search took a shift one
  line of text off, 62 pixels where the crawl moves 3.75. Scoring four candidates at full size
  on the transitions fixed that.
- **Again.** Bars in three groups whose brightness rises by about 12 cd/m2 from bar to bar and
  falls back after 12 bars passed every rule set in form D: the shift explains each change to
  within the critical difference but for the bar at which the run starts again, and no bar
  looks like the bar a period away, so the line test finds no repeat. The test asks time
  instead of space: the same change at the same place a fixed number of frames ago. It keeps 5%
  to 15% of the transitions of the pans and brings WCAG failures back on the street pan clip and
  on the two cuts with pans.
- **A repeat only across a change, and the old picture where the shift took it.** With form E
  the pinned flash tests ran for the first time, and at least 39 failed before the run was
  stopped: 20 of the NHK/JBA tests, 7 of the extended-failure tests, 6 of the balanced
  transitions, 3 each of the analyser's and the area tests. A light that goes out was explained
  by any shift that brings dark ground over it. Step 2b asks where the light went. The other
  change stops the line test from taking a flat stretch for a repeat, which had kept 23% to 55%
  of the transitions of real pans. With both, 36 of the 39 pass again. The cost: the credits
  crawl fails the broadcast rule sets again, because step 2b reads whole pixels and the crawl
  moves 3.75 a frame, and the sea waves fail WCAG again. Step 2b at a quarter of a pixel was
  not built.

## Generated scenes

90 frames of 960 by 540 at 30 frames per second (150 for the stripes and squares that go on and
off together), written without loss and run through the build. A tile has 64 pixels at this
size and the range is 48. Each cell is ITU-R / WCAG / Trace. Ofcom, ISO and NHK/JBA have ITU-R's
verdict on every row. The forms are those of the table above: A is the shift alone, D has share,
path and line, E adds again, F is all six.

| Scene | Today | A | D | E | F |
| --- | --- | --- | --- | --- | --- |
| Bars in two groups, a change every 3 frames | **100.0** / **100.0** / **fail** | pass / pass / pass | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Bars in three groups, a change every frame | **100.0** / **100.0** / **fail** | pass / pass / pass | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Bars in two groups, every 3 frames, brightness up and down by 12 cd/m2 from bar to bar | **100.0** / **100.0** / **fail** | pass / pass / pass | **25.4** / **42.1** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Bars in three groups, every frame, the same steps | **100.0** / **100.0** / **fail** | pass / pass / pass | **43.3** / **64.7** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Bars in three groups, every 2 frames, the same steps | **100.0** / **100.0** / **fail** | pass / pass / pass | **35.2** / **52.1** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Bars in four groups, every frame, steps of 7 cd/m2 | **100.0** / **100.0** / **fail** | pass / pass / pass | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Bars in three groups, every frame, brightness up by 12 cd/m2 for 12 bars and back at once | **100.0** / **100.0** / **fail** | pass / pass / pass | pass / pass / pass | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| The same, every 2 frames | **100.0** / **100.0** / **fail** | pass / pass / pass | pass / pass / pass | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Bars in three groups with steps that drift 1 pixel a change | **100.0** / **100.0** / **fail** | pass / pass / pass | **95.3** / **100.0** / **fail** | **99.8** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| The same, 3 pixels a change | **100.0** / **100.0** / **fail** | pass / pass / pass | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Bars in two groups with steps that drift 1 pixel a change | **100.0** / **100.0** / **fail** | pass / pass / pass | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Bars of 8 pixels in three groups with steps that drift 2 pixels a change | **100.0** / **100.0** / **fail** | pass / pass / pass | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Stripes of 24 pixels that go on and off together every 3 frames | **50.0** / **56.5** / **fail** | pass / pass / pass | not run | **50.0** / **56.5** / **fail** | **50.0** / **56.5** / **fail** |
| The same stripes, two bursts of 7 changes | **50.0** / **56.5** / **fail** | pass / pass / pass | not run | **50.0** / **56.5** / **fail** | **50.0** / **56.5** / **fail** |
| Random squares of 24 pixels, a third of the frame, two bursts of 7 changes | **32.9** / **52.7** / **fail** | pass / **27.4** / pass | not run | **30.1** / **52.6** / **fail** | **32.9** / **52.7** / **fail** |
| Lights in 1 of 4 rows of 8 pixels, a texture in the others that moves as they change | **61.6** / **80.5** / **fail** | pass / pass / pass | **25.5** / **29.7** / pass | **29.3** / **35.0** / **fail** | **29.8** / **36.8** / **fail** |
| The same, lights in 2 of 5 rows | **67.9** / **81.8** / **fail** | pass / pass / pass | **41.9** / **47.0** / **fail** | **43.8** / **50.3** / **fail** | **44.2** / **51.2** / **fail** |
| The same, lights in 1 of 2 rows | **74.3** / **87.8** / **fail** | pass / pass / pass | **50.3** / **53.5** / **fail** | **52.9** / **57.1** / **fail** | **53.3** / **58.1** / **fail** |
| Squares of 16 pixels in two groups that drift 1 pixel up a change | **56.3** / **56.2** / **fail** | pass / pass / pass | **55.3** / **56.2** / **fail** | **56.3** / **56.2** / **fail** | **56.3** / **56.2** / **fail** |
| The same with squares of 8 pixels | **100.0** / **100.0** / **fail** | pass / pass / pass | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| Squares of 16 pixels in two groups under a zoom of 0.3% a frame | **64.5** / **88.2** / **fail** | pass / pass / pass | **64.2** / **87.2** / **fail** | **64.3** / **87.8** / **fail** | **64.4** / **88.1** / **fail** |
| Squares of 16 pixels in two groups, two bursts of 7 changes | **50.0** / **50.0** / **fail** | pass / pass / pass | **50.0** / **50.0** / **fail** | **50.0** / **50.0** / **fail** | **50.0** / **50.0** / **fail** |
| Squares in two groups on the left 35%, a texture that pans 5 pixels a frame on the rest | **77.0** / **99.5** / **fail** | pass / **39.6** / pass | **77.0** / **99.5** / **fail** | **77.0** / **99.5** / **fail** | **77.0** / **99.5** / **fail** |
| The same with a change every frame and a pan of 16 pixels a frame | **82.5** / **100.0** / **fail** | pass / pass / pass | **34.8** / **63.7** / **fail** | **53.8** / **70.8** / **fail** | **66.3** / **87.3** / **fail** |
| Flat stripes that flash 3.75 times a second between a texture that pans 8 pixels a frame | **100.0** / **100.0** / **fail** | pass / pass / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** | **100.0** / **100.0** / **fail** |
| A texture that turns 0.5 degrees a frame, new noise on the left 40% | **58.9** / **100.0** / **fail** | **38.2** / **90.2** / **fail** | **58.9** / **100.0** / **fail** | **58.9** / **100.0** / **fail** | **58.9** / **100.0** / **fail** |
| A texture that turns 0.5 degrees a frame | **36.6** / **83.2** / pass | **32.8** / **79.4** / pass | **36.6** / **83.2** / pass | **36.6** / **83.2** / pass | **36.6** / **83.2** / pass |
| A texture under a zoom of 1% a frame | **34.4** / **80.0** / pass | pass / **64.2** / pass | **32.3** / **80.0** / pass | **32.8** / **80.0** / pass | **33.5** / **80.0** / pass |

The last three rows are the motions that one shift does not cover. A turn and a zoom of a
texture fail today, which is a false alarm, and they fail with every form but A, which passes
the zoom under ITU-R. A test for motion that covers them needs more than a shift.

50 of the 69 scenes of the [second page](motion-second-attempt.md#generated-scenes) ran as well:
lights lit in turn, reversals, noise, and flashes with motion. Of the 46 of them that fail ITU-R
today, form A passes 31, among them every scene of lights in two and three
groups, every reversal and the texture that goes forward and back. New noise in blocks of 1 to 32
pixels drops from 100% of the frame to 36% to 41% under ITU-R, and in blocks of up to 16 pixels
it passes the Trace proposal: the shift explains many of its transitions by chance. Forms E and F
pass none of the 46.

### The scenes that became tests

Five scenes are tests in `crates/seizurecheck-core/tests/flash/motion_acceptance.rs`, on frames of
480 by 270 with half the lengths named above:

1. `bars_lit_in_turn_whose_brightness_rises_from_bar_to_bar_fail_every_rule_set`: the bars
   that passed form D, with a change at every frame and at every second frame.
2. `lights_between_rows_of_a_texture_that_moves_as_they_change_fail_every_rule_set`: lights in
   1 of 4 rows, with a texture of two levels in the others.
3. `lights_lit_in_turn_beside_a_pan_fail_every_rule_set`: squares in two groups beside a pan of
   one square a frame.
4. `stripes_of_lights_that_go_on_and_off_together_fail_every_rule_set`.
5. `stripes_that_flash_between_a_texture_that_pans_fail_every_rule_set`. The dark state of the
   stripes is 18.2 cd/m2. With 20.4 cd/m2 form A kept the test passing, because black then
   differs from the dark state by the critical difference and explains nothing.

With the switch on, the 12 tests of the file give:

| Form | Tests that fail | Which |
| --- | --- | --- |
| A | 12 of 12 | In 10 every rule set passes the scene. New noise in blocks of 4 pixels passes the Trace proposal only, and test 5 passes ITU-R, Ofcom, ISO and NHK/JBA |
| D | 2 | Test 1 passes every rule set. Test 2 passes the Trace proposal |
| E | 0 | |
| F | 0 | |

Scenes of the table that did not become tests: the drifting bars, the bursts, the zoom and the
squares that drift up keep their verdicts under every form but A, and the seven tests the file
already had fail under A for the same reason.

Test 5 differs from its scene under form A. The scene of the table passes WCAG, and the test,
on a frame of half the size, fails it. The cause was not looked into.

## seizurecheck's own tests

`cargo test -p seizurecheck-core --test flash --test documented_cases --test pattern` and the
command's test on Trace's videos, with the switch on in the build on top of `71964b2`.

- Form E: at least 39 tests of `flash` fail. The run was stopped there.
- Form F: `documented_cases` (13 tests), `pattern` and the command's Trace test pass. Of the 417
  tests of `flash`, 403 pass and these 14 fail:

| Test | What changes |
| --- | --- |
| `area::two_areas_that_flash_out_of_step_add_up` | 10 and 10 of 64 pixels that flash at alternate frames pass ITU-R, Ofcom and ISO where all three fail. The frame is 8 by 8 pixels, so a tile is one pixel |
| `synchrony::opposite_directions_in_the_same_frame_do_not_add_up` | Two areas at 1920 by 1080, one rising while the other falls, pass WCAG where it fails |
| `fine_patterns::checkerboards_with_squares_of_4_and_5_pixels_count_in_full` | A reversing checkerboard with squares of 5 pixels at 1920 by 1080 passes ITU-R and WCAG where both fail |
| `fine_patterns::checkerboards_with_squares_of_1_to_3_pixels_do_not_count_under_wcag` | Fails. Its verdicts were not read |
| `fine_patterns::bars_behave_as_the_decision_record_says` | Fails. Its verdicts were not read |
| `stated_viewing::what_counts_as_a_fine_pattern_follows_the_stated_screen` | Fails. Its verdicts were not read |
| `trace::every_trace_expectation_is_met_or_listed_as_not_met` | 14 verdicts on Trace's videos differ from Trace's lists that match today: three videos under each of ITU-R, Ofcom and ISO (two of `broadcast_30fps_01`, one of `broadcast_30fps_inf01`), four under the Trace proposal (`trace24_30fps_01`, `trace24_30fps_area_combo01`, two of `trace24_30fps_inf01`) and one under WCAG (`wcagc_30fps_area01`) |
| `trace::agreement_per_set` | `broadcast_30fps_01` agrees on 38 of 40 where 40 are pinned. The test stops there |
| `trace::the_combined_sets_fail_for_the_kinds_their_lists_name` | A combined set no longer fails for a kind its list names |
| `result_digest::the_results_on_the_trace_media_have_not_changed_without_a_new_analysis_version` | The digest moves with the verdicts above |
| `generated_digest::the_results_on_generated_content_have_not_changed` | The digest moves |
| `time_range::the_synchrony_gate_reads_past_the_end_of_a_range` | A pinned result moves |
| `balanced_transitions::a_pan_across_a_texture_balances_for_the_most_part` | The note of ADR 0158 counts a pan's transitions, and the reading drops them |
| `balanced_transitions::boxes_add_up_over_the_bands_of_a_frame_on_every_number_of_threads` | The same |

The first three and the three Trace tests are flashes that pass. These 14 tests are the guard
for those cases: a later reading has to keep them, with the switch on, before it is measured on
anything else. Forms A to D did not run on the suites.

## Real footage

### The harmless clips

Whole files, largest area, ITU-R / Ofcom / WCAG / Trace. ISO has Ofcom's verdict and NHK/JBA
ITU-R's on every row. Form A ran on the first six.

| Clip | Today | A | E | F |
| --- | --- | --- | --- | --- |
| `tears-of-steel-street-pan.mov` | **26.9** / **32.1** / **81.3** / **fail** | pass / pass / pass / pass | pass / pass / **25.1** / pass | pass / pass / **26.9** / pass |
| `tears-of-steel-credits-crawl.mov` | **34.8** / **37.8** / **47.8** / pass | pass / pass / pass / pass | pass / pass / pass / pass | **34.5** / **37.4** / **47.8** / pass |
| `tears-of-steel-dark-interior.mov` | pass / pass / **43.7** / pass | pass / pass / pass / pass | pass / pass / pass / pass | pass / pass / pass / pass |
| `car-park-portrait-25fps.mpg` | pass / pass / **65.4** / pass | pass / pass / pass / pass | pass / pass / **56.1** / pass | pass / pass / **62.1** / pass |
| `sea-waves-pier.webm` | pass / pass / **32.8** / pass | pass / pass / pass / pass | pass / pass / pass / pass | pass / pass / **26.1** / pass |
| `big-buck-bunny-meadow-1080p60.mp4` | pass / pass / **44.4** / **fail** | pass / pass / **34.4** / pass | pass / pass / **44.4** / **fail** | pass / pass / **44.4** / **fail** |
| `big-buck-bunny-fade-to-black-1080p30.mp4` | pass / pass / **29.3** / **fail** | not run | pass / pass / **29.2** / **fail** | pass / pass / **29.2** / **fail** |

Every other harmless clip below 2160p passes every rule set today and with forms E and F.

| Fail, of 23 clips with a verdict | Today | E | F | Second attempt |
| --- | --- | --- | --- | --- |
| ITU-R, Ofcom, ISO, NHK/JBA | 2 | 0 | 1 | 1 |
| WCAG | 7 | 4 | 6 | 5 |
| Trace proposal | 4 | 2 and the forest clip, which did not run | the same | 4 |

The two 2160p clips did not run with the reading. They pass ITU-R, Ofcom, ISO and WCAG today, and
the counts take them as passing. The forest clip, one of the two, fails the Trace proposal today.

What moves in each clip that still fails with form F:

- Credits crawl: lines of text at an even distance, 3.75 pixels a frame. The shift explains 70%
  of the transitions where form E explained 91%, which puts most tiles under 7/8.
- Street pan: the whole picture, across house fronts. WCAG fails for 0.3 s with 26.9%.
- Car park: a hand-held walk past a fence near the camera. No one shift fits both depths.
- Sea waves: the whole picture, across wave crests. WCAG fails for 0.1 s with 26.1%.
- Meadow: a wing that beats.
- Fade to black: nothing moves.

### Cuts of the film and of the stroboscope file

| Cut | Today | A | E | F |
| --- | --- | --- | --- | --- |
| Tears of Steel, 24 s around the tracking shot at 272 s | **60.8** / **63.6** / **97.1** / **fail** | pass / pass / pass / pass | pass / pass / **44.3** / pass | pass / pass / **53.1** / pass |
| Tears of Steel, 10 s around the camera move past the panels at 48 s | **26.9** / **30.5** / **85.0** / **fail** | pass / pass / pass / pass | pass / pass / **48.9** / **fail** | pass / pass / **55.2** / **fail** |
| Tears of Steel, 12 s of the credits | **37.9** / **40.8** / **56.3** / pass | pass / pass / pass / pass | pass / pass / pass / pass | **37.7** / **40.5** / **56.3** / pass |
| Tears of Steel, 8 s around the hologram at 308 s | **35.5** / **38.3** / **86.8** / **fail** | pass / pass / **67.0** / **fail** | **35.5** / **38.1** / **86.8** / **fail** | **35.5** / **38.2** / **86.8** / **fail** |
| Tears of Steel, 16 s around the fight at 469 s | **85.6** / **88.6** / **99.9** / **fail** | not run | **84.5** / **87.0** / **99.9** / **fail** | **85.0** / **88.0** / **99.9** / **fail** |
| Tears of Steel, 15 s around the rifle fire at 492 s | **72.3** / **76.6** / **100.0** / **fail** | pass / **26.2** / **99.4** / **fail** | **52.8** / **61.5** / **100.0** / **fail** | **56.4** / **63.7** / **100.0** / **fail** |
| Stroboscope file, its first 4 s with the LED flashes | pass / pass / **57.7** / pass | pass / pass / pass / pass | pass / pass / **49.3** / pass | pass / pass / **54.7** / pass |

### What each test keeps

Form F, first detection stage, shares of all transitions of the clip. "Path" is the transitions
of the frames that the path test keeps whole.

| Clip | Explained | Dropped | Kept by share | by line | by again | by path |
| --- | --- | --- | --- | --- | --- | --- |
| Tracking shot cut | 85% | 42% | 9% | 19% | 15% | 2% |
| Street pan clip | 77% | 33% | 15% | 16% | 9% | 8% |
| Dark interior | 73% | 29% | 9% | 20% | 7% | 19% |
| Camera move past the panels, cut | 58% | 16% | 15% | 7% | 5% | 36% |
| Sea waves | 69% | 16% | 36% | 7% | 2% | 10% |
| Car park | 65% | 8% | 33% | 4% | 2% | 29% |
| Credits crawl | 70% | 2% | 67% | 1% | 0% | 0% |
| LED flash cut | 60% | 8% | 47% | 3% | 2% | 0% |
| Hologram cut | 34% | 3% | 11% | 1% | 1% | 60% |

With form E the credits crawl has 91% explained and 56% dropped, with 8% kept by share, 9% by
line and 18% by again.

### The footage that flashes

Form F, in 11 time ranges that hold today's failures, against today's results on the whole
files. `Lightningblackout1.webm` and the stroboscope file ran whole.

| File and range | Today | Form F |
| --- | --- | --- |
| `Lightningblackout1.webm` | 1.12 to 1.68 s under every rule set | identical |
| Stroboscope file, ITU-R, Ofcom, ISO, NHK/JBA | one, three, three and three spans, up to 80% | identical |
| Stroboscope file, WCAG, LED flashes | 0.90 to 1.57 s with 31%, 1.90 to 3.43 s with 58% | 0.90 to 1.53 s with 31%, 2.20 to 3.37 s with 55% |
| Stroboscope file, WCAG from 5.2 s on, and Trace | two spans with 100%; three spans up to 78% | identical; 77% |
| `Lightningstorm01.webm`, 60 to 72 s and 190 to 198.8 s | 65.47 s and 194.32 s under every rule set | identical, but for one span of the Trace proposal |
| The same file, Trace proposal at 62.18 to 62.39 s | fails with 4 pixels at 7 transitions | passes |
| Night-vision file, 148 to 156 s and 184 to 190 s | WCAG 73% and 40%, Trace two spans | identical |
| Tears of Steel, 304 to 312 s, the hologram | 308.5 s under every rule set, ITU-R 36%, Ofcom 38% | identical |
| Tears of Steel, 462 to 502 s, ITU-R | five spans: 465.5 s 45%, 469.0 s 86%, 492.0 s 72%, 496.3 s 29%, 497.3 s 35% | four: 44%, 85%, 56%, and 497.5 s 26% |
| The same range, Ofcom and ISO | seven spans: 465.5 s 49%, 469.0 s 89%, 491.9 s 77%, 495.9 s 33%, 497.2 s 41%, 500.3 s 28%, 500.5 s 25% | four: 48%, 88%, 64%, and 497.3 s 30% |
| Tears of Steel, 44 to 56 s, the panels | ITU-R 27%, Ofcom 31% at 48.2 s, WCAG 85% | ITU-R and Ofcom pass, WCAG 55% |
| Tears of Steel, 268 to 288 s, the tracking shot | ITU-R 61%, Ofcom 64%, WCAG 97%, Trace two spans | ITU-R, Ofcom and Trace pass, WCAG 53% in three spans |
| Tears of Steel, 652 to 698 s, the credits | ITU-R 38%, Ofcom 41%, WCAG 56% | the same, 0.2 to 0.4 s shorter |

- The flash at 62.2 s of the lightning file is a real one, judged from still frames: the sky
  goes bright and dark. Four pixels carry the failure under the Trace proposal today. With
  form F they lose a transition. That is a failure at a flash that is lost.
- The spans the fights lose under Ofcom are at 495.9 s and at 500.3 and 500.5 s. Still frames
  show a robot that falls under a fast tilt of the camera, with thin beams, and a hand-held
  move across organ pipes. They look like motion. The real-footage page calls these spans
  unsettled.
- The rifle fire at 492 s keeps failing with 56% and 64% where it has 72% and 77%. The
  smallest margins of a flash are the LED flash at 0.9 s, 6 points over WCAG's limit, and the
  hologram, 10 points over ITU-R's.

## Cost

CPU time of one analysis on two threads, and the peak memory of the process, one run each, on a
machine that ran other work at the same time.

| Clip | Today | Form F | More time | More memory |
| --- | --- | --- | --- | --- |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | 132.4 s, 1080 MB | 149.1 s, 1173 MB | 13% | 93 MB |
| `fence-line-prairie.webm` | 104.9 s, 947 MB | 111.1 s, 996 MB | 6% | 49 MB |
| `sea-waves-pier.webm` | 104.9 s, 969 MB | 138.8 s, 1039 MB | 32% | 70 MB |
| `big-buck-bunny-meadow-1080p60.mp4` | 277.3 s, 1223 MB | 341.2 s, 1297 MB | 23% | 74 MB |

The reading runs on every frame that has a transition, so footage that passes pays too.
`cargo xtask benchmark` did not run: the reading had failed the pinned tests by then.

## The pairs of pictures

A flash, for the texts, is a pair of opposing changes of luminance at a place on the screen. A
motion leaves the luminance of each thing as it is and moves the thing. A video is a grid of
lights, so any motion can be shown by lights that change, and the frames of the two are then
the same. A reading that looks at frames can only ask whether a motion could have made them. The
five pairs below are the cases where it could, and a flash made them.

| Pair | Flash | Motion | Equal? | Test that parts them | Where the test fails |
| --- | --- | --- | --- | --- | --- |
| 1 | Lights in `N` groups that are lit in turn | A picture with period `P` along the motion, panned by `P / N` at each change | Exactly, in every pixel of every frame | None for `N` of 3 or more. For `N = 2` the picture is back in place after two changes (path) | Line and again fail the flash again and keep every pan across a picture that repeats: text, windows, railings, waves. With form F a reversing checkerboard with squares of 5 pixels and two areas that change in opposite directions still pass |
| 2 | A light that goes out or comes on | Dark ground that moves over the light, or a light that moves into view | Exactly when the light leaves by the edge of the frame or something as dark as the ground covers it. Otherwise only in the pixels that change | Step 2b: the light has to be found where the shift took it | Built at whole pixels, it fails the credits crawl again |
| 3 | An area that lights up next to one that is lit | A flat lit area whose edge moves on | Exactly when the lit area reaches the edge of the frame. Otherwise only in the pixels that change | None was built. The still pixels of the lit area would have to be asked | Two areas that flash out of step, each lit for two of four frames, pass ITU-R, Ofcom and ISO with form F on a frame of 8 by 8 pixels |
| 4 | Lights lit in turn whose neighbours differ by less than the critical difference | A ramp of brightness, panned by one light | No. They differ by less than the detector counts as a change | Again: the same change at the same place before | It keeps 5% to 15% of the transitions of the pans |
| 5 | A flash between or over a texture that moves | The texture alone | No. The shift explains a share of the flash's transitions by chance, half of them for a texture of two levels | Share: 7/8 of a tile | A flash on less than a seventh of a tile, and it keeps 9% to 67% of the transitions of the harmless clips |

Pair 1 is the one no test on frames can settle. A fence filmed in a pan of a third of its period
a frame and lights in three groups lit in turn are one sequence. seizurecheck fails it today, the
fence and the lights alike, because each pixel goes through pairs of opposing changes. Whether
it should is a question for a text.
[ADR 0178](../adr/0178-one-shift-for-the-whole-picture-is-not-adopted-either.md#two-sequences-that-are-the-same-frames)
says what the texts have on it.

Pairs 2 and 3 are equal only at the edge of the frame or under a cover that cannot be seen.
Elsewhere they differ in pixels that do not change, and all three attempts asked only the pixels
that do. Pairs 4 and 5 are not equal. They are inside the tolerance a test for motion needs for
blur, noise and light that changes along a pan.

## The chosen values

None has a source in a text.

| Value | Where | What fixes it, and the side it errs on |
| --- | --- | --- |
| Range of 96 pixels | step 1 | The fastest pan of the reference set moves 67 pixels a frame at 1920 by 1080. Larger explains more by chance |
| Tile of 128 pixels | step 3 | The box of ADR 0158. Not varied |
| Share of 7/8 | share | The reasoning above for a texture of two levels. Loose for a flash on less than a seventh of a tile |
| Steps up to a third of the path in a second | line | Not varied. Longer steps keep more pans |
| Three places on the way | line | Not varied |
| Sample of 128 transitions a tile | line, again | Not varied |
| 4 pixels around the place | again | Not varied. It lets a slow drift of the lights count as the same place |
| 3 quarters of a pixel, in quarters | step 1 | The crawl moves 3.75 pixels a frame. Not varied |
| Coarsest range of 8 pixels | step 1 | Not varied |
| Three coarse candidates and one from rest | step 1 | One candidate lost the credits |
| About 20 000 pixels per level | step 1 | Not varied |
| Up to 8192 transitions to score a candidate | step 1 | Not varied |

## What was not run

- The two 2160p clips, with any form.
- The five flashing files whole. They ran in the ranges of the table, with form F. A run with
  form E was stopped after the first file.
- Form A on the test suites and on the harmless clips that pass today. Forms B to D on most
  clips.
- `cargo xtask benchmark`.
- Step 2b at a quarter of a pixel, and a test that asks the still pixels of a tile.

## What a fourth attempt starts from

- The acceptance tests are now 12, and the 14 pinned tests above are named as the second guard.
- One shift per frame is enough for the pans of the reference set. A zoom and a turn need more,
  and no false alarm that stays is one.
- "A shift explains this transition" holds for flashes too: exactly for pairs 1 to 3 and by
  chance for pair 5. Each test that takes a pair back costs transitions of real motion. Six
  tests ended at 1 clip under the broadcast rule sets and 6 under WCAG, and four tests, which
  gain the most, pass flashes.
- Pair 1 with three or more groups needs a text or a measurement, not a test. If a picture in
  steady flow is no flash, lights lit in turn in three or more groups pass by that decision,
  and the line and again tests can go, which keep up to a fifth of the transitions of the pans.
- Open, and the one thing here that a build could still settle: a test on the whole tile, the
  still pixels with the ones that change, for pairs 2 and 3.
- What would change this is what ADR 0156 named, with one more: a published method, measured
  verdicts of Harding FPA on the acceptance tests and the harmless clips, or a text that says
  which side pair 1 is on.
