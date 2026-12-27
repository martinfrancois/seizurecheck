---
status: accepted
date: 2026-12-27
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pixels are marked when the second count is within 2 percent

## Context and Problem Statement

The HTML report marks the pixels over the limit at the first frame of a failure. They come from a second count
that starts a few seconds before the failure
([ADR 0511](0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md)). ADR 0511 drops the marks
when the flash area of that count differs from the one the analysis measured by a single pixel. It expected that
for about one failure in eleven. When a failure comes after some seconds of other footage it is far more frequent:
52 of 114 failures in the measurement below
([issue 1182](https://github.com/martinfrancois/seizurecheck/issues/1182)).

The two counts do the same work on the same frames. They differ because the rule sets that count between turning
points compare a pixel with its last turning point, however long ago that was. The second count does not know the
turning points before its first frame, so some pixels get one transition more or fewer.

How close must the second count be for the report to mark its pixels, and what does the report say then?

## Decision Drivers

* The reader should see which part of the picture to change.
* The report must not pass off the marked pixels as the ones the check counted when they are not all the same.
* The check must not take longer.
* No verdict, count or area of the analysis may change.

## Considered Options

* Mark the pixels of a second count within 2%, and give both counts
* Look back further when the counts differ
* Keep the pixels while the analysis runs
* Mark only when the counts are equal

## Decision Outcome

Chosen option: "Mark the pixels of a second count within 2%, and give both counts", because it marks nearly all of
these failures and costs no time.

**The bound.** Both counts must break the same limit at the failure's first frame. The second count ends soon after
that frame, so the end of the failure is not compared. Then these must hold, where 2% is of the flash area that the
analysis measured, or of the frame's width and height for a rectangle:

* The flash area differs by up to 2%. 51 of the 52 failures are within that. At that size the marked pixels still show
  the right part of the picture.
* Each side of the rectangle around the pixels differs by up to 2%.
* A lost part of the picture should be noticed. ITU-R, Ofcom, ISO and NHK/JBA count luminance in two ways, called
  readings here, and the flash area is the larger one. A part that only the smaller reading finds could be missing
  unseen. So the smaller reading must be close too, in its area and its rectangle. Two readings of nearly the same size
  can change places, so either pairing may be the close one. The smaller reading may grow by more when the largest one
  holds its pixels, because then the marks stay the same. And the rectangle of each reading of the analysis must hold
  as many marked pixels as that reading had, less 2%.

A red flash can have a third reading, from the second red test. Only the two largest are compared. That is enough,
because the red flashes with marks are counted within 66 ms, so they depend on no frame older than the second count
reads. Red turning points can be older, but in a red flash they only find areas that change together, which get no
marks. Under NHK/JBA they can also deny a luminance flash the relaxed tier. That decides whether it fails, not which
pixels are marked.

**The outline.** It is the rectangle of the analysis, as on the still frames, so that all pictures of a failure show the
same place. A marked pixel can lie a little outside it. In 5 of the 52 failures the two rectangles differed.

**What the caption says.** When the areas and rectangles of all readings are equal, the caption stays as it was. When
one differs, it gives the count of the check first, which the verdict rests on, and then the second count. Under WCAG
both are the pixels in the window that holds the most, and the caption says so. The number of white pixels and their
share of the frame follow on their own, because they cover the whole frame and all readings. When the readings make
them more than the second count, the caption says that they come from two ways of counting. Equal numbers need not be
the same pixels, so the caption says that they may not be.

**Above the bound.** No pixels are marked. The report gives the reason as before, and both counts.

### Consequences

* Good, because 111 of the 114 failures get a marked picture, where 62 did before.
* Good, because the reader is told whenever the areas or rectangles are not those of the check.
* Bad, because a white pixel can be one that the check did not count, and the picture does not show which one.
* Bad, because the comparison uses numbers and rectangles, not pixels. A part of the picture that was lost goes unseen
  when the second count marks as many other pixels inside the same rectangle, and under WCAG the window hides what
  changed outside it. On a stated screen WCAG has one reading for each field and distance. Only the two largest are
  compared, so a part that only a smaller one finds can be lost unseen. The rule of ADR 0511 had the same gaps. The
  measurement below has their size on a screen that is not stated.
* Bad, because every failure keeps the area and rectangle of two readings.
* Neutral, because a second count that finds no failure at that frame still gives no marks and no second number.

### Confirmation

* `a_second_count_is_close_up_to_2_percent`, `a_smaller_reading_may_grow_within_the_pixels_of_the_largest_one`,
  `a_smaller_reading_that_is_somewhere_else_is_not_close`,
  `the_marked_pixels_are_compared_with_the_largest_reading_of_the_whole_frame`,
  `the_rectangle_of_a_reading_holds_its_pixels_less_2_percent` and
  `two_readings_of_nearly_the_same_size_may_change_places` in `crates/seizurecheck-core/src/analysis/marking.rs` test
  each part of the bound at its limit.
* `a_second_count_a_little_smaller_than_the_analysis_marks_its_own_pixels` in
  `crates/seizurecheck-core/tests/flash/marking.rs` makes the two counts differ by 1% and by 3%, and counts from the
  start of the video as a check. `a_second_count_without_one_of_two_readings_marks_nothing` loses a part of the picture
  while the flash area stays as large, once while the smaller reading grows elsewhere.
  `a_reading_that_grew_over_the_same_pixels_leaves_the_marks` keeps the marks.
* `a_second_count_close_to_the_check_marks_its_pixels_and_gives_both_counts`,
  `a_close_second_count_of_a_window_says_so`, `a_second_count_as_large_with_another_rectangle_says_so` and
  `a_second_count_far_from_the_check_marks_nothing_and_gives_both_counts` in `crates/seizurecheck-cli/tests/reports.rs`.
* `a_marked_picture_from_a_count_that_differs_gives_both_counts` in `crates/seizurecheck-report/tests/html.rs`.

## Pros and Cons of the Options

### Mark the pixels of a second count within 2%, and give both counts

The report compares the two flash areas and accepts a small difference.

* Good, because it needs no further work on any frame.
* Bad, because the marks can be a few pixels off.

### Look back further when the counts differ

A failure whose counts differ is counted once more from an earlier frame.

* Good, because the marks stay exact.
* Bad, because three more seconds still leave 26 of the 114 failures without marks. Only a count from the start of
  the video agreed for all of them.
* Bad, because the report of a short video already spends much of its time on this count
  ([issue 1053](https://github.com/martinfrancois/seizurecheck/issues/1053)).

### Keep the pixels while the analysis runs

The analysis copies the pixels over the limit when a failure starts, and no frame is counted twice.

* Good, because the marks are exact.
* Good, because it saves the whole second count, about 5 s for a feature film.
* Bad, because the analysis counts in batches and merges pixels with the same history, so the code that decides
  verdicts would carry the needs of the report. That is why ADR 0511 rejected it.

### Mark only when the counts are equal

The rule of ADR 0511.

* Good, because every white pixel is one the check counted.
* Bad, because nearly half of the failures in longer footage have no marked picture.

## More Information

Measured on 2026-12-27 with four clips of the reference media in a row (`big-buck-bunny-fast-cuts-1080p30.mp4`,
`sintel-cave-dark.mkv`, `bird-720p.webm` and `fence-line-prairie.webm`), scaled to 1280x720 at 25 frames per second
and repeated. A flash was drawn over a part of the picture for two seconds, in three strengths, from 11 different
times between 11 and 41 seconds on. All six rule sets together reported 114 failures to mark.

| Look back | Equal | Different |
| --- | --- | --- |
| as in ADR 0511 | 62 | 52 |
| 1 s longer | 73 | 41 |
| 3 s longer | 88 | 26 |
| from the start of the video | 114 | 0 |

Of the 52, half differ by no more than 0.03% of the area, 49 by no more than 0.24%, and the other three by 1.2%,
1.5% and 7.7%. The one with 7.7% stays without marks, and so do two with 0.03%, whose rectangle ends 69 rows further
down in the analysis.

The white pixels of each failure were also compared with those of a count from the start of the video, pixel by pixel.
For the rule sets that measure the whole frame, at most 0.13% of them were missing or too many. For WCAG it was at most
7.0%, all outside the window. The median was about 0.006%.

Keeping the pixels while the analysis runs is the better way in the long run. Look at it again when the batches keep
the pixels over a limit for another reason, when the time of the second count matters more, or when readers need
marks that are exact.
