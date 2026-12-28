---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13", "martinfrancois accepted this on 2026-12-28"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A video whose shape changes is measured in frames of the shape of the screen

Narrowed by [ADR 0614](0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md),
which gives a video whose shape and colours change a verdict.

Narrowed by [ADR 0622](0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md),
which gives interlaced video a verdict.

## Context and Problem Statement

A browser that records a window writes another picture size when the window is resized, and a phone does when it
is turned. The shape of the picture then changes within the video. Players show such a file, and seizurecheck
gave it no verdict ([issue 924](https://github.com/martinfrancois/seizurecheck/issues/924)). The analysis needs
one frame size for the whole video. [ADR 0563](0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md)
enlarges pictures of one shape to the largest one and leaves a change of the shape out, because no single way to
bring a picture of another shape to the frame is right under all rule sets. Which frames give such a file a
verdict?

This decision narrows ADR 0563.

## Decision Drivers

* A flash or a pattern that one part of the file fails for on its own also fails the whole file, wherever the
  part stands. Joining the part to other pictures must not hide it.
* A flash that spans the change counts.
* A file that a rule set passes in each part should not fail for the way it is measured.
* A file whose shape stays the same is read as before, once and with the same report.

## Considered Options

* Fit each picture into the screen for the rule sets with a window, and stretch it for the others
* Fit each picture into the frame for all rule sets
* Stretch each picture to the frame for all rule sets
* Analyse each shape on its own and carry the history of each pixel over the change
* Give no verdict

## Decision Outcome

Chosen option: "Fit each picture into the screen for the rule sets with a window, and stretch it for the others",
because each rule set then gets the pictures in the way that keeps what it measures.

* The frame has the shape of the screen: 16:9 by default, the size given with `--shown-at`, or the width and
  height given with `--screen`. A screen given by its diagonal has no known shape, so the file gets no verdict
  and the message asks for a width and a height.
* The frame is the smallest of that shape that holds every picture, so none is shrunk. Pictures of 720 by 1280
  and 1280 by 720 pixels get frames of 2275 by 1280. The side that follows from the other one is rounded down.
  Rounded up, it would make the windows of WCAG and Trace a little larger than for the part alone, and a flash
  just over the limit there could pass.
* A frame can have at most 268,435,455 pixels. No picture that FFmpeg decodes has more, and a long and narrow
  `--shown-at` could otherwise ask for terabytes. By default this refuses the file, with exit code 2. Where the user
  stated a size or a distance, the run ends unfinished with exit code 3, as for every setting that leaves no frame:
  the same file can get a verdict without it.
* WCAG 2.3.1 and the Trace proposal limit the area inside a window of fixed size on the screen. They get each
  picture with its shape kept, as large as the frame holds, and with black beside it. A player that fills the
  screen shows it so, and the window covers what it covers on the part alone.
* ISO 9241-391, ITU-R BT.1702-3, Ofcom and NHK/JBA limit a share of the picture. They get each picture stretched
  to fill the frame, so that everything keeps its share. With black beside it, a portrait picture covers a third
  of the frame, and a flash over all of it would count as just above the quarter that ITU-R allows. One
  over 70 % of it would pass.
* With `--shown-at`, WCAG and Trace get each picture stretched too, and one reading is enough.
  [ADR 0370](0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md) defines the size as the one at which
  the page draws the picture, so each picture is drawn at that size and not inside it.
* Both ways repeat whole columns and rows as
  [ADR 0612](0612-repeated-rows-and-columns-keep-the-share-of-single-lines.md) chooses them. No sample is mixed.
* The file is analysed twice when rule sets of both kinds are selected, and once otherwise. With a time range both
  read the margins that all selected rule sets need. Both readings
  decode the same frames at the same times, and one report joins them. When either reading gives no verdict,
  the whole file gets none. A second reading that gave another number of frames would also end the run without
  a verdict.
* The still pictures of the report and the marks on them are read without a seek, because a seek can pass over the
  header that states the size or the pixel shape of the pictures after it. FFmpeg would then give them those of
  another part. The same holds where only the size or the crop changes. VP8 and VP9 still seek, as every key frame
  there states its size. Without a seek, a failure after the first 1,000 frames gets no marks
  ([ADR 0511](0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md)), and the report says so.
* Two pictures have one shape under the rule of ADR 0563, up to 1 part in 100. Pictures that differ in size by
  less than that, one wider and the other higher, also count as one shape now.
* The other obstacles of ADR 0563 stay: interlaced pictures, colour tags or a pixel format that change, colours
  that follow from the height, and a pixel shape that only a picture header states. Where one of them comes with
  the change of the shape, the message names it, because no frame size settles it.

Stretching changes the width of stripes, which the pattern rules of ITU-R, Ofcom, NHK/JBA and ISO look at. The
frame has the shape of the screen, so a stretched picture is never narrower or lower on the screen than on
its own. Stripes can only get wider. By default they stay in the band of the pattern rules, whose coarse limit is a
pair of 414 pixels at 1080 lines. A pattern needs more than five pairs, and five periods of more than 384 pixels do
not fit into 1920. Stripes too fine for the band on their own can enter it, which is the stricter reading.

A stated screen can have a lower limit: a pair of 25.5 mm on a screen of 480 by 270 mm seen from 600 mm. Vertical
stripes in a portrait picture get about three times as wide and could pass it. So the file gets no verdict where the
frame has room for five periods above the coarse limit and a selected rule set has a pattern rule. That is so on
most desks, and with `--shown-at` above about 2,068 CSS pixels. The message says so and asks to leave the options
out or to select WCAG and Trace alone. Judging the pictures with black beside them as well would not do: a pattern
that fills a portrait picture covers a third of that frame.

With `--shown-at`, a part on its own is measured more strictly in two points. A size of another shape than the
picture has two scales, one across and one down. The band of the pattern rules takes the stricter one at each end,
and the exception of WCAG for fine patterns takes the smaller one for both sides. In frames of the shape of that
size there is one scale. So stripes, or a balanced checkerboard, that are too fine on the page can fail in the part
alone and pass in the joined file. The joined file is measured at the size the page draws, so it stays so.

WCAG and Trace also warn of a flash on an object that may move, where the lit area of the frame changes by more than
a tenth. With black beside it a portrait picture covers about a third of the frame, so the lit area has to change by
about a third of that picture. A warning changes no verdict.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): the stricter
reading, as no standard speaks of it. Fitting for all rule sets is less strict for shares, and stretching for
all is less strict for some windows.

### Consequences

* Good, because browser and phone recordings get a verdict.
* Good, because each part of the file fails as it does on its own, but for the fine patterns above with
  `--shown-at`, and for an area within a few percent of a limit in a part that is enlarged, as in ADR 0563.
* Bad, because such a file takes about twice the time under all six rule sets, besides the pass that finds the
  sizes. A file whose shape stays the same takes neither.
* Bad, because the frames of the two readings differ, and a place or a size in the report counts in those of its
  rule set. An interpretation says which.
* Bad, because the flash maps of such a file have no picture below them when it is read twice. The page holds one
  picture for all maps, and it could show the frames of one reading only.
* Bad, because a player that resizes its window to each part shows the pictures at another size than a screen
  that stays the same.
* Bad, because a file with a stated screen on a desk gets no verdict under the pattern rules.
* Neutral, because the analysis versions stay: every file this changes had no verdict.

### Confirmation

`a_flash_in_a_portrait_part_counts_before_and_after_a_landscape_one` in
`crates/seizurecheck-cli/tests/findings.rs` compares each part on its own with the joined file, in both orders:
a block that fills a quarter of the window, a small block that must not fail when it is stretched, and a flash
over the top of the picture. It does so for the whole file, for a time range and for a size on a web page. It
also checks that the maps of a file read twice stand without a picture.
`a_portrait_part_keeps_the_exact_area_limit_of_wcag_beside_a_landscape_one` there has a block on each side of the
limit. `a_shape_that_changes_with_another_reason_to_refuse_the_file_gets_no_verdict` in
`crates/seizurecheck-cli/tests/cli.rs` checks that the other obstacles end the run without a report.
`a_flash_that_spans_a_change_of_the_shape_is_counted` in `crates/seizurecheck-cli/tests/cli.rs` checks a flash
that no part has often enough, for each of the six rule sets.
`a_picture_of_another_shape_stands_in_black_or_fills_the_frame` in
`crates/seizurecheck-decode/tests/decode/sizes.rs` checks the samples of both ways and that both give the same
frames at the same times. The tests in `crates/seizurecheck-cli/src/shapes.rs` check that a file of one shape is read
once, the frames of each kind of viewing condition, and the refusal for a near screen. Those in
`crates/seizurecheck-core/src/pattern/band.rs` check when a frame has room for stripes past the coarse limit, on both
sides.

## Pros and Cons of the Options

### Fit each picture into the screen for the rule sets with a window, and stretch it for the others

The file is read in one way or both, by the kind of area limit of the rule sets.

* Good, because the window and the share both stay what they are on each part.
* Bad, because of the second reading and of two frames in one report.

### Fit each picture into the frame for all rule sets

Each picture keeps its shape and stands in black.

* Good, because one reading is enough and it shows what a full screen shows.
* Bad, because a flash over a part of a portrait picture counts with a third of its share, and four rule sets
  would pass it.

### Stretch each picture to the frame for all rule sets

Each picture fills the frame and loses its shape.

* Good, because one reading is enough and every share stays.
* Bad, because a block in a portrait picture gets three times as wide in the window of WCAG and Trace. Small
  harmless blocks would fail, and two blocks that share a window on the screen can end up in different ones and
  pass.

### Analyse each shape on its own and carry the history of each pixel over the change

Each part is measured in frames of its own.

* Good, because each part is measured exactly as on its own.
* Bad, because what the analysis remembers of each pixel would have to be scaled in its place, in every part of
  the analysis, and for the same two kinds of rule sets.

### Give no verdict

The file is refused, as before.

* Good, because nothing is measured in a way that a player might not show.
* Bad, because recordings that every player shows stay unchecked.

## More Information

martinfrancois accepted this decision on 2026-12-28.
