---
status: accepted
date: 2026-12-08
decision-makers: ["martinfrancois, for the units, the inch written `in`, the required unit and one parser, on [issue 577, state the screen and the distance the way people know them](https://github.com/martinfrancois/seizurecheck/issues/577)", "implementing coding agent, for the rest"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# A screen and a distance are stated with their units

Narrowed by [ADR 0442](0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md):
for patterns, a diagonal takes the coarse end of the band from a 16:9 screen of that diagonal
turned the other way from the video.

Narrowed by
[ADR 0436](0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md):
the picture is stretched to square pixels first, so the frame's shape below includes the shape of
its pixels.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md):
one of the two options without the other ends the run with code 3.

## Context and Problem Statement

[ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md) took a
stated viewing condition as `--screen-mm 509x286 --viewing-distance-mm 711`: the width and height
of the screen's picture and the viewing distance, in whole millimetres. Most people know their
screen by its diagonal in inches, "a 27-inch monitor", and their distance roughly in centimetres.
Few know the picture's width and height in millimetres, so they had to look up or work out two
numbers before they could state a screen
([issue 577](https://github.com/martinfrancois/seizurecheck/issues/577)).

On 2026-12-07 martinfrancois decided four points: the inch is written `in`, both values take the
units `mm`, `cm`, `m` and `in` with decimals, one parser reads them, and the unit is required, so
that `23` is never ambiguous. He also asked that the summary and the reports give each value as
the user gave it and in millimetres. Which options take the values, how does a diagonal become a
picture, how exact is a value, and what happens when only one of the two is given?

## Decision Drivers

* A user states the screen as they know it, by its diagonal or by its picture's size.
* A missed hazard is worse than a false rejection: where the input leaves a choice, the stricter
  reading applies.
* Window sizes come from integer arithmetic, the same on every platform.
* A message that refuses a value says what is wrong and gives an example to copy.
* Until version 1.0.0 an option is renamed without an alias
  ([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)).

## Considered Options

* `--screen` and `--distance` with the unit in the value, a diagonal taken in the video's own shape
* The same, a diagonal taken as a 16:9 screen unless `--aspect` states another shape
* One option per unit or per way of stating the screen, such as `--screen-diagonal-in 27`
* Whole millimetres as before, with an example that converts inches

## Decision Outcome

Chosen option: "`--screen` and `--distance` with the unit in the value, a diagonal taken in the
video's own shape", because it takes both ways people know a screen in one option, and the shape
it assumes gives the smallest flash windows any screen of the stated diagonal can give, with no
third option to learn.

How it works:

- `--screen SIZE` takes a diagonal, such as `27in`, or the picture's width and height joined by
  `x` with one unit at the end, such as `509x286mm` or `50.9x28.6cm`. `--distance LENGTH` takes
  one length, such as `70cm`. The units are `mm`, `cm`, `m` and `in`, in lower case, written
  right after the number. 1 in is 25.4 mm exactly.
- `crates/seizurecheck-cli/src/quantity.rs` reads every value with a unit, so later options with a
  unit take the same form and refuse a value in the same words. It refuses a number without a
  unit, an unknown unit, a unit after each number, a comma for the point, a space before the
  unit, `×` for `x`, 0, and three numbers. Each message gives an example, such as "23 has no
  unit; write one of mm, cm, m or in right after the number, such as 23in".
- The two options come together. Either one alone ends the run with code 2 and a message that
  names the other with an example, such as "--screen needs --distance, the distance from the
  viewer's eyes to the screen, such as --distance 70cm". A default for the missing one would
  mix a stated setup with an assumed one, and the default distances of patterns are in picture
  heights, which have no meaning for the flash windows of a stated screen.
- The core holds a length in whole micrometres with the unit it was given in, from 1 micrometre
  to 1 kilometre. A value finer than a micrometre, such as `23.0625in` (585,787.5 micrometres),
  is refused, with each number to the nearest micrometre in millimetres as its example,
  `585.788mm`, or the option's own example when a number rounds to none. 1 kilometre keeps every product within 128 bits: a diagonal squared times a frame
  side squared is at most 10^18 times (2^32)^2, about 1.8 * 10^37.
- A diagonal `d` gives the picture of the frame's own shape: `d * w / sqrt(w^2 + h^2)` wide and
  `d * h / sqrt(w^2 + h^2)` high for a frame of `w` by `h` pixels, each rounded up to a
  micrometre in integer arithmetic. Among all screens of one diagonal, the one with the frame's
  shape shows the largest picture: on a wider screen the picture fills the height, which is
  lower, and on a narrower one the width, which is narrower. A larger picture holds fewer frame
  pixels per millimetre, so the windows of WCAG and the Trace proposal cover no more pixels than
  on any other screen of that diagonal, with the lowest area limits. The smaller window is taken as
  the stricter one, as [ADR 0049](0049-flash-area-windows-scale-with-the-frame.md) takes it when
  it rounds a window down. It is not stricter for every layout of flashing pixels: a few
  separate pixels can make up a quarter of a larger window and less of a smaller one. WCAG's 0.1
  degree for fine patterns covers no more pixels either, so no more patterns count as fine. Rounding up
  makes the picture a little larger, which makes the windows smaller as well.
- The frame's shape is its pixels' shape as the analysis has them: the pixel aspect ratio is not
  applied ([ADR 0081](0081-rotation-and-pixel-shape-are-reported-not-applied.md)), as for a
  stated width and height.
- The pattern band of a stated screen is worked out from the picture in millimetres, a
  micrometre count divided by 1000 in a float. The division is exact for whole millimetres.
- The summary's line labelled "Screen" gives each value as the user gave it and, where the user
  gave another unit or a diagonal, in millimetres to a tenth: "23in diagonal (509.2×286.4 mm),
  seen from 71cm (710 mm), as you stated". Its hint for the default reads "set yours (example):
  --screen 23in --distance 71cm". The JSON report's `viewing_condition` holds `screen` and
  `distance` as given, written back from the micrometres with as many decimals as they need, and
  `screen_diagonal_mm` (null for a width and height), `screen_width_mm`, `screen_height_mm` and
  `viewing_distance_mm` to the micrometre, the width and height being those of the picture the
  analysis used.
- `--screen-mm` and `--viewing-distance-mm` are gone, with no alias (ADR 0357).

This record narrows ADR 0070 (the form of the input, decimals to the micrometre, a diagonal),
[ADR 0106](0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md) (the
names of the two options) and
[ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md) (the words
of the line labelled "Screen" and its hint).

### Consequences

* Good, because `--screen 27in --distance 70cm` states a screen as people know it.
* Good, because a phone held upright with a vertical video, stated as `--screen 6.1in`, gets a
  picture of 9:16 at 6.1 inches, 17% wider than the real one on a 19.5:9 phone, so its windows
  are smaller than the real ones. A 16:9 screen assumed for every diagonal would take it as a
  landscape screen 76 mm high, the vertical video as 42.7 mm wide against the real 64.9 mm, and
  allow 2.3 times the real flash area.
* Good, because a screen in tenths of a millimetre, such as a phone of 64.9 by 140.7 mm, is
  stated as it is measured.
* Bad, because for patterns a diagonal is strict at the fine end of the band only. On a screen of
  another shape than the video the real picture is smaller and its stripes finer, so stripes too
  coarse to count on the picture of the diagonal can count on the real one: a vertical 1080 by
  1920 video stated as `--screen 27in --distance 70cm` misses pairs of about 96 to 170 pixels
  that a 27-inch 16:9 monitor from 70 cm shows in the band. The row "A screen stated by its
  diagonal" of [What a pass does not cover](../what-a-pass-does-not-cover.md) names it, and
  [issue 617](https://github.com/martinfrancois/seizurecheck/issues/617) is to close it. Stating
  the picture's width and height gives the real band.
* Bad, because scripts that pass `--screen-mm` or `--viewing-distance-mm` stop working.
* Neutral, because a 23-inch screen stated as `23in` gives windows a pixel smaller than
  `509x286mm` on a 1920 by 1080 frame (467 by 350 and 415 instead of 468 by 351 and 416): its
  picture is 509.175 by 286.411 mm, wider than 509 mm.

### Confirmation

- `a_screen_and_a_distance_take_each_unit`,
  `a_screen_or_a_distance_without_a_unit_it_reads_is_refused`,
  `a_screen_needs_a_distance_and_a_distance_a_screen` and
  `a_stated_screen_replaces_the_default` in `crates/seizurecheck-cli/tests/cli.rs`, and
  `a_stated_viewing_condition_is_recorded` in `crates/seizurecheck-cli/tests/reports.rs`, run the
  command with each unit, decimals, a diagonal, a width and height, a refusal of each kind,
  either option alone, and the JSON fields.
- The unit tests of `crates/seizurecheck-cli/src/quantity.rs` hold every refusal message and the
  value written back as given.
- `a_diagonal_gives_a_picture_of_the_frame_s_own_shape`,
  `a_diagonal_sizes_the_windows_on_its_picture`,
  `a_screen_and_a_distance_stated_to_the_micrometre_size_the_windows` and
  `a_length_can_be_one_kilometre_at_most` in
  `crates/seizurecheck-core/tests/flash/stated_viewing.rs` hold the picture, the windows and the
  limit. The expected sizes were worked out in exact integer and 50-digit decimal arithmetic
  outside the code base.

## Pros and Cons of the Options

### `--screen` and `--distance` with the unit in the value, a diagonal taken in the video's own shape

One option for the screen and one for the distance, each value a number with its unit. A single
number is the diagonal, two numbers are the width and height.

* Good, because both ways of knowing a screen fit one option, and the unit can't be mistaken.
* Good, because the assumed shape gives the smallest flash windows of all screens of that
  diagonal, whatever the video's shape.
* Bad, because for patterns it is lenient at the coarse end of the band when the screen's shape
  differs from the video's (issue 617).

### The same, a diagonal taken as a 16:9 screen unless `--aspect` states another shape

What [issue 577](https://github.com/martinfrancois/seizurecheck/issues/577) put forward as maybe
closer to the screens people have: most monitors and televisions are 16:9.

* Good, because the picture is the real one for a 16:9 screen with the shape stated or left out.
* Bad, because a vertical video on a phone held upright, the way most such videos are watched,
  gets a picture two thirds as wide as the real one unless the user knows to add
  `--aspect 9:19.5`, and a flash area of up to 2.3 times the real limit passes.
* Bad, because a third option to learn.

### One option per unit or per way of stating the screen, such as `--screen-diagonal-in 27`

Options such as `--screen-diagonal-in`, `--screen-cm` and `--distance-cm`, each a bare number.

* Good, because the parser reads plain numbers.
* Bad, because the number of options grows with the units, and "screen inches" does not say that
  the number is the diagonal.
* Bad, because the unit sits in the option's name, which martinfrancois's decision of 2026-12-07
  moved into the value.

### Whole millimetres as before, with an example that converts inches

Keep `--screen-mm` and `--viewing-distance-mm` and show how to convert a diagonal by hand.

* Good, because nothing changes for the code.
* Bad, because the user still works out two numbers before stating a screen, the problem of
  issue 577.

## More Information

- The picture of a 23-inch diagonal on a 16:9 frame, in 50-digit decimal arithmetic: 584.2 mm
  times 16 / sqrt(337) is 509.17442... mm and times 9 / sqrt(337) is 286.41061... mm, stored as
  509,175 and 286,411 micrometres. 27 inches give 597,727 by 336,222 micrometres, so
  `--screen 27in --distance 70cm` gives the windows of the 27-inch row in ADR 0367, 392 by 294
  pixels on a 1920 by 1080 frame.
- The 9:16 picture of a 6.1-inch diagonal is 75.96 by 135.04 mm; a 19.5:9 phone of 6.1 inches
  is 64.93 by 140.68 mm, and a vertical 9:16 video on it 64.93 by 115.43 mm. A 16:9 landscape
  screen of 6.1 inches is 135.04 by 75.96 mm, and the vertical video on it 42.73 by 75.96 mm. The
  window's area grows with the square of the pixels per millimetre: (64.93 / 42.73)^2 = 2.31.
- The names read as one family with the options that follow:
  [issue 404](https://github.com/martinfrancois/seizurecheck/issues/404) adds the size at which a
  web page shows a file as `--shown-at 300x200px`, with `px` the CSS pixel, and
  [issue 581](https://github.com/martinfrancois/seizurecheck/issues/581) moves `--memory-mb` to
  `--memory 4GB`. Both can read their value with the same parser, each with its own units.
