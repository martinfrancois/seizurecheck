---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent, under martinfrancois's instruction of 2026-12-20 to implement the 0.4.0 milestone issues]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A screen stated by its diagonal takes the coarse end of the pattern band from a 16:9 screen turned the other way

## Context and Problem Statement

`--screen 27in` states a screen by its diagonal. [ADR 0369](0369-a-screen-and-a-distance-are-stated-with-their-units.md)
takes the picture to have the video's own shape at that diagonal, the largest picture any screen
of that diagonal shows. That is the strict end for the flash windows of WCAG and the Trace
proposal, and for the fine end of the band of stripe periods. It is the lenient end for the
coarse end of the band: on a screen of another shape the picture is smaller, its pixels are
seen at more pixels per degree, and stripes too coarse to count on the assumed picture can be in
the band on the real one.

A vertical video of 1080 by 1920 pixels stated as `--screen 27in --distance 70cm` is 336.2 by
597.7 mm in its own shape, 39.24 pixels per degree, so pairs coarser than 95.7 pixels did not
count. A 27-inch 16:9 monitor shows it 189.1 by 336.2 mm, 69.77 pixels per degree, where pairs
up to 170.2 pixels are in the band
([issue 617](https://github.com/martinfrancois/seizurecheck/issues/617)). Which picture should
the coarse end of the band come from when the screen is stated by its diagonal?

## Decision Drivers

* A missed hazard is worse than a false rejection: where the input leaves a choice, the stricter
  reading applies, as ADR 0369 says for the flash windows.
* `--screen 27in` stays one option, with no shape to state.
* A screen stated by its width and height keeps the one band its picture and distance give.
* The band is worked out once per video, so the choice adds no cost per frame.

## Considered Options

* The coarse end from a 16:9 screen of the diagonal turned the other way from the video
* The coarse end from the video's own picture, as before
* A shape stated with the diagonal, such as `--screen 27in --aspect 16:9`
* The coarse end from the most elongated screen that is sold, such as 32:9

## Decision Outcome

Chosen option: "The coarse end from a 16:9 screen of the diagonal turned the other way from the
video", because it closes the case of the issue with the screen shape of HDTV and of most
televisions and monitors, keeps `--screen 27in` one option, and costs nothing per frame.

How it works:

- The fine end of the band and the flash windows stay on the picture of the video's own shape
  at the diagonal, each side rounded up to a micrometre (ADR 0369).
- The coarse end is taken on a 16:9 screen of the stated diagonal, 16 by 9 being the picture
  shape of ITU-R BT.709-6, part 2, item 1.1. It is turned the other way from the video: standing
  upright, `9 * D / sqrt(337)` wide and `16 * D / sqrt(337)` high, for a landscape or square
  video, and lying for a vertical one. Of the two 16:9 screens of the diagonal it is the one
  that shows the video smaller, so it puts the most coarse stripes in the band. Each side is
  rounded down to a micrometre, which makes the screen a little smaller and the coarse end a
  little coarser.
- The video fills that screen as far as its shape allows, so its pixels per millimetre are
  `max(width / w', height / h')` for a screen of `w'` by `h'` millimetres. The distance stays the
  stated one.
- The analysis versions of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA go up, because a
  video can fail now that passed before.
- A result under a diagonal lists the interpretation `pattern-coarse-end-on-a-16-9-screen`. A
  pattern failure gives each stripe period in cycles per degree on both pictures, in the JSON
  field `cycles_per_degree_at_coarse_end`, which was `cycles_per_degree_from_farthest` and now
  also holds the coarse-end figure of the default viewing condition and of a size shown at. The
  HTML report says "on the picture of the video's shape" and "on a 16:9 screen turned the other
  way".

### Consequences

* Good, because a vertical 1080 by 1920 video stated as `--screen 27in --distance 70cm` now
  counts pairs up to 170.2 pixels, 184.1 along a scan line, the band of a 27-inch 16:9 monitor
  that shows it: `a_vertical_video_on_a_diagonal_fails_coarse_stripes_that_a_16_9_screen_shows`
  fails still level stripes of 176 pixels a pair, which passed before.
* Good, because a landscape video stated by a phone's diagonal, `--screen 6.1in`, gets the coarse
  end of a phone held upright, the way many people watch a landscape video in a feed.
* Bad, because a landscape video on a television that nobody turns upright gets a coarse end up
  to 16/9 times as coarse as the real one: a 1920 by 1080 video stated as `--screen 27in
  --distance 70cm` counts pairs up to 170.2 pixels where the real 27-inch 16:9 screen counts up
  to 95.7. Stating the picture's width and height, such as `--screen 597.7x336.2mm`, gives the
  real band.
* Bad, because a screen longer than 16:9 still shows the video smaller than the band assumes: a
  1920 by 1080 video stated as `--screen 6.1in --distance 30cm` counts pairs up to about 323
  pixels, and a 6.1-inch 19.5:9 phone held upright shows pairs up to about 378 in the band. The
  row "A screen stated by its diagonal" of
  [What a pass does not cover](../what-a-pass-does-not-cover.md) names it.
* Bad, because scripts that read `cycles_per_degree_from_farthest` from the JSON report must read
  `cycles_per_degree_at_coarse_end`.
* Neutral, because the fine end and the flash windows do not change, and a screen stated by its
  width and height keeps one picture and one band.

### Confirmation

`the_band_and_the_tile_are_those_of_the_pattern_model` in
`crates/seizurecheck-core/src/pattern/band.rs` pins the band of a 27-inch diagonal for a 1080 by
1920 and a 1920 by 1080 frame, with values worked out outside the code. The tests of
`crates/seizurecheck-core/tests/pattern/diagonal.rs` check the verdicts, and
`a_pattern_on_a_screen_stated_by_its_diagonal_gives_both_figures` in
`crates/seizurecheck-cli/tests/findings.rs` checks the two figures in the reports.

## Pros and Cons of the Options

### The coarse end from a 16:9 screen of the diagonal turned the other way from the video

The fine end stays on the picture of the video's own shape, and the coarse end comes from the
video on a 16:9 screen of the same diagonal turned the other way. The issue suggests it.

* Good, because the screens most people state by a diagonal are 16:9 televisions and monitors,
  and phones held either way, so the coarse end covers the common screens in both orientations.
* Good, because it is a second picture in the band's one computation, with no new option.
* Bad, because a television is checked as though it could stand upright, which can fail coarse
  stripes that its real screen shows outside the band.
* Bad, because a screen longer than 16:9 is not covered.

### The coarse end from the video's own picture, as before

The band keeps both ends on the picture of the video's own shape.

* Good, because the band stays one picture and one distance.
* Bad, because it misses the stripes of the issue on the screen most people would state.

### A shape stated with the diagonal, such as `--screen 27in --aspect 16:9`

A second option states the screen's shape, and the picture of the video is fitted into it, as
the discussion of [issue 577](https://github.com/martinfrancois/seizurecheck/issues/577)
weighed.

* Good, because the band is the real one whenever the user knows the shape.
* Bad, because a diagonal without the option still needs a rule for the coarse end, so it does
  not settle this question.
* Bad, because it adds an option to learn, where width and height already state any screen
  exactly.

### The coarse end from the most elongated screen that is sold, such as 32:9

The coarse end comes from the longest screen shape of any monitor or phone, turned the other way.

* Good, because it covers phones of 19.5:9 to 21:9 and ultrawide monitors as well.
* Bad, because no shape is the last one: a 32:9 screen turned the other way shows a 16:9 video
  at 0.27 of the diagonal against 0.49 on a 16:9 screen, nearly twice as coarse a coarse end
  again, for screens few people have.
