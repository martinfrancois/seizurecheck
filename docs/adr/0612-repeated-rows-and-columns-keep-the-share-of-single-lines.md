---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Repeated rows and columns keep the share of single lines

## Context and Problem Statement

seizurecheck repeats whole rows or columns to make pixels square
([ADR 0436](0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md)) and to
enlarge a picture to the largest one of its video
([ADR 0563](0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md)). Each pixel used
to be the stored one under its centre. From 720 to 1080 lines that repeats every second row, and with pixels of
3:2 every second column. The rows between them then make up a third of the picture and not half. A flash in
every second row of the top 60 % of a picture covers 30 % of it, which ITU-R BT.1702-3 fails above 25 %. It
counted as 20 % once larger pictures followed, and passed
([issue 930](https://github.com/martinfrancois/seizurecheck/issues/930)). In the repeated rows it counted as
40 %. How does an area in single rows or columns keep its share?

## Decision Drivers

* The standards give their limits as a share of the picture, and a player shows each stored row equally high.
* No sample changes, and the picture stays within about a pixel of what a player shows (ADR 0436).
* Stripes must still be found where they were, also fine ones that slant.
* The analysis should not take much longer.

## Considered Options

* Spread the repeated lines evenly over the rows at each distance, and read patterns with even spacing
* Spread them alike for both checks
* Also measure the picture as stored
* Weigh each stored row and column the same when an area is added up
* Repeat each line the same number of times

## Decision Outcome

Chosen option: "Spread the repeated lines evenly over the rows at each distance, and read patterns with even
spacing", because no one choice of rows serves both checks and each can have its own without a second reading of
the video.

Every stored row is shown `n` or `n + 1` times, as before. Which rows get the one more is chosen from the first
row to the last. The rows are grouped by their place in every 2, every 3 and so on up to every 8, and all rows
are one more group. Each group is due its part of the repeated rows. A row is repeated when its groups are, on
a weighted mean, more than half a row behind. The group of all rows weighs 16 and each other one 1, so a row
stays near its place. From 720 to 1080 lines the pattern starts with the second, third, sixth and seventh of
eight rows. Columns are treated alike.

The pattern check reads the picture with the choice of before, in which each pixel is the stored one under its
centre. Every stored row is in the stretched picture, so the frame only says which row and column stands at each
place of the picture for the pattern check, and the luminance is put in that order. Stripes that slant are why.
They stay one pattern only while the repeated rows and columns lie at even distances. With the choice for the
shares, HDV pictures full of stripes that slant, three light and three dark ones in every ten stored pixels of a
row, passed ITU-R BT.1702-3 with a warning that the stripes do not continue from line to line. They fail with
even distances. The same held for stripes of twelve pixels in 1280 by 720, enlarged to 1920 by 1080.

The numbers come from the 258 pairs of 240, 270, 288, 352, 360, 480, 486, 540, 544, 576, 640, 704, 720, 768, 800,
854, 960, 1024, 1080, 1088, 1152, 1280, 1440 and 1920 lines in which the larger is at most 4 times the smaller.

| Rows of one group | Largest error of their share, before | After, all sizes | After, from 480 rows on |
| --- | --- | --- | --- |
| Every 2nd | 33 % | 0.6 % | 0.6 % |
| Every 3rd | 50 % | 2.5 % | 1.4 % |
| Every 4th | 60 % | 3.3 % | 1.7 % |
| Every 5th | 67 % | 9.7 % | 3.6 % |
| Every 6th | 50 % | 3.3 % | 2.3 % |
| Every 7th | 8.6 % | 6.7 % | 4.2 % |
| Every 8th | 78 % | 11.1 % | 8.1 % |

An error of 11.1 % of every 8th row is 1.4 % of the picture. A row now starts at most 1.1 rows from its
exact place, against half a row before.

Rows further apart than every 8th, and rows in no regular order, get no such promise. Every 9th row alone
covers at most 11 % of the picture, under the limit of each rule set that takes a share of the whole picture.
Several rows of such a longer group can cover more than a limit and lose up to about a third of their share:
from 704 to 1024 columns, as with 704 by 576 pixels of 16:11, the third, fifth and seventh of every 11 columns
cover 27.3 % and count as 19.3 %. They counted as 18.8 % before. In a few sizes such a group loses more than it
did, as from 360 to 480 lines, where the three least repeated rows of every 11 cover 27.2 % and count as 24.6 %,
after 27.3 %. Groups up to every 16th would keep the loss under about an eighth, but a row could then start 1.2 rows
from its place. A flash in such a group is most likely one made for a test, so the choice stays, and the
[limits page](../what-a-pass-does-not-cover.md) names the loss. Rows in no regular order are repeated about as
often as the others, unless they are chosen to follow the pattern above.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): step 1c. The
standards count area, and the size at which a file stores its picture is not part of the area.

### Consequences

* Good, because a flash in single rows or columns counts with the share it has in the stored picture, also
  where it counted with too much.
* Good, because the pattern check finds in every video what it found before.
* Bad, because the shortened pass of the analysis, which first bounds the patterns of each frame, reads frames
  as they are. A video with repeated rows or columns goes to the full analysis at once, or at its first
  enlarged picture, and takes longer. Interlaced, PQ and HLG video did so before.
* Bad, because the luminance of the pattern check is a plane of its own there. By the code that is up to 12 bytes
  more for each pixel in each photometry that measures patterns, and the estimates of
  [ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md) leave at least 28.
* Bad, because the place of a pattern in the report can be about a pixel off in the still picture, which is the
  one for the flashes.
* Neutral, because whether stripes a pixel wide count at the fine end of the band still depends on the
  stretched picture, as before. They can pass in a stretched picture and fail as stored, or the other way round.
* Neutral, because the analysis version of every rule set goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): videos whose pixels are not square show
  other columns twice.

### Confirmation

`single_lines_at_any_distance_up_to_8_keep_their_share_of_the_picture` and
`every_stored_line_is_shown_near_its_place` in `crates/seizurecheck-decode/src/pixel_shape.rs` check the
choice for common sizes. `the_pattern_check_reads_evenly_spaced_lines` there,
`the_picture_for_the_pattern_check_is_turned_with_the_picture` in `crates/seizurecheck-decode/src/orientation.rs`
and `patterns_are_measured_in_the_stripe_lines_of_the_frames` in
`crates/seizurecheck-core/src/analysis/parallel.rs` check the picture for the pattern check.
`fine_stripes_that_slant_fail_where_lines_are_repeated` and `fine_stripes_fail_whichever_column_is_dark` in
`crates/seizurecheck-cli/tests/findings.rs` run stripes that slant and upright ones.
`a_flash_in_every_second_line_keeps_its_share_where_lines_are_repeated` in
`crates/seizurecheck-cli/tests/findings.rs` checks that ITU-R fails the file of the issue, and one with pixels
of 3:2, with a share of 30 %. The tests of ADR 0436 and ADR 0563 on fine and coarse stripes pass as before.

Five clips of the reference set were stored in five ways: at 1440 by 1080, 1280 by 1080 and 720 by 480 pixels
that are not square, interlaced at 1440 by 1080, and at 1280 by 720 before a second at 1920 by 1080. The old
and the new choice of rows gave each of the 25 files the same verdict under every rule set. The number of
findings changed in one, from 4 to 5: under WCAG 2.3.1 for a clip at 720 by 480. No interlaced file that passed
a rule set fails it now.

## Pros and Cons of the Options

### Spread the repeated lines evenly over the rows at each distance, and read patterns with even spacing

Each check gets the choice of repeated rows and columns that serves it, from one stretched picture.

* Good, because every rule set and window gets shares near the exact ones without a change of its own.
* Good, because patterns are found as before.
* Bad, because the share is near the exact one and not equal to it.
* Bad, because the shortened pass does not read such frames.

### Spread them alike for both checks

Only the choice of the rows and columns to repeat changes, with a rule that keeps upright and level stripes of 2
to 6 rows one pattern.

* Good, because the analysis stays as it is.
* Bad, because many fine stripes that slant are no longer found. No order that gives every second row its share
  repeats rows at even distances, so no other rule helps.

### Also measure the picture as stored

Each part of one size would be analysed at its own size too, and a fail of either would be a fail.

* Good, because the shares are exact.
* Bad, because every anamorphic video would take about twice the time and memory.
* Bad, because the windows of WCAG and Trace would need a height and a width of their own for the stored
  picture, and a flash that counts with too much in the repeated rows would still fail.

### Weigh each stored row and column the same when an area is added up

A pixel would count with a weight that depends on how often its row and column are repeated.

* Good, because the shares are exact.
* Bad, because the analysis adds up areas in many places, 64 pixels at a time, and each would need the weights.

### Repeat each line the same number of times

The picture would grow until every row and column is repeated equally, 720 lines to 2160 and not 1080.

* Good, because the shares are exact.
* Bad, because the analysis would read 4 times the pixels of 1920 by 1080, and 9 times for pixels of 4:3.
